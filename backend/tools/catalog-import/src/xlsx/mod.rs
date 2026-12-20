//! Streaming reader for `.xlsx` workbooks (zip + `quick-xml`).
//!
//! Sheets are never loaded whole: [`Workbook::sheet_rows`] yields one row at a
//! time. Formulas are not evaluated; the cached `<v>` value is used.

mod entry;
mod parts;
mod rows;

use std::collections::HashMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};

use crate::names;
use crate::styles::Styles;
use xlcalc::addr::parse_a1;

pub(crate) use entry::{attr, resolve_ref};
use entry::{parse_rels, read_part, sheet_parts};
use rows::CellParser;
pub use rows::Rows;

#[derive(Debug, thiserror::Error)]
pub enum XlsxError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("xml error: {0}")]
    Xml(String),
    #[error("workbook part missing: {0}")]
    MissingPart(String),
    #[error("unsupported zip compression for {0}")]
    Unsupported(String),
    #[error("cell {cell}: shared string index is missing or out of range")]
    BadSharedString { cell: String },
    #[error("sheet not found: {0}")]
    SheetNotFound(String),
    #[error("merged range `{0}` is not a valid A1 range")]
    BadMergeRef(String),
    #[error("cell reference `{0}` is missing or not a valid A1 address")]
    BadCellRef(String),
    #[error("cell {cell}: style index `{value}` is not a number")]
    BadCellStyle { cell: String, value: String },
}

/// Splits `C16` / `$C$16` into (column text as written, 1-based column index, row).
/// `None` unless the column is within `A..=XFD` and the row within `1..=1048576`.
pub(crate) fn split_a1(r: &str) -> Option<(&str, u32, u32)> {
    let (col, row) = parse_a1(r)?;
    let digits = r.find(|c: char| c.is_ascii_digit())?;
    Some((&r[..digits], col, row))
}

pub(crate) fn xe(e: impl Display) -> XlsxError {
    XlsxError::Xml(e.to_string())
}

/// An XML error with the byte position (in the decompressed part) it was found at.
pub(crate) fn xe_at(e: impl Display, pos: u64) -> XlsxError {
    XlsxError::Xml(format!("{e} (at byte {pos})"))
}

/// Type of a cell value (the `t` attribute), for constants and for the cached
/// result of a formula alike.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CellKind {
    /// No `t` attribute or `t="n"`; `value` is the raw `<v>` text.
    #[default]
    Number,
    /// `s`, `str`, `inlineStr` (and `d`, kept as its ISO text).
    Text,
    /// `b`; `value` is `"1"` or `"0"`.
    Bool,
    /// `e`; `value` is the error literal, e.g. `#N/A`.
    Error,
}

/// Shared-formula membership of a cell (`<f t="shared" si=".." ref="..">`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedFormula {
    /// Group index.
    pub si: String,
    /// The cell carries the formula text (all others are children).
    pub master: bool,
    /// Range of the group, present on the master only.
    pub range: Option<String>,
}

/// One non-empty cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Column letters, e.g. `"C"`.
    pub col: String,
    /// 1-based row number.
    pub row: u32,
    /// Raw cached value: exact `<v>` text for numbers, the string for text.
    pub value: String,
    /// Type of `value`.
    pub kind: CellKind,
    /// Formula text, if the cell has one. A shared-formula child reports the
    /// master's text untranslated; see [`Cell::shared`] and
    /// [`crate::shared_formulas`] for the cell-specific formula.
    pub formula: Option<String>,
    /// Shared-formula group of the cell, if any.
    pub shared: Option<SharedFormula>,
    /// Cell style index (`s` attribute); see [`Workbook::fill_rgb`].
    pub style: Option<u32>,
    /// The cell's `<row>` has `hidden="1"`.
    pub row_hidden: bool,
}

impl Cell {
    /// The text Excel shows for the cell: a number in General format (15
    /// significant digits, so `1.5999999999999999` is `1.6`), anything else as
    /// stored. The one rule for list options in the schema and the template.
    #[must_use]
    pub fn display_text(&self) -> String {
        if self.kind == CellKind::Number {
            general(&self.value)
        } else {
            self.value.clone()
        }
    }

    /// A1-style reference, e.g. `"C18"`.
    #[must_use]
    pub fn reference(&self) -> String {
        format!("{}{}", self.col, self.row)
    }
}

/// A number as Excel shows it in General format: 15 significant digits, the
/// shortest text.
fn general(raw: &str) -> String {
    let Ok(x) = raw.trim().parse::<f64>() else {
        return raw.to_owned();
    };
    if !x.is_finite() {
        return raw.to_owned();
    }
    format!("{x:.14e}")
        .parse::<f64>()
        .map_or_else(|_| raw.to_owned(), |y| y.to_string())
}

/// A merged range, 1-based and inclusive; the anchor is the top-left cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeRange {
    pub first_row: u32,
    pub first_col: u32,
    pub last_row: u32,
    pub last_col: u32,
}

impl MergeRange {
    /// Parses `B2:D4`; a reversed range (`D4:B2`) is normalised.
    fn parse(range: &str) -> Result<Self, XlsxError> {
        let (from, to) = range.split_once(':').unwrap_or((range, range));
        let (Some((_, c1, r1)), Some((_, c2, r2))) = (split_a1(from), split_a1(to)) else {
            return Err(XlsxError::BadMergeRef(range.to_owned()));
        };
        Ok(Self {
            first_row: r1.min(r2),
            first_col: c1.min(c2),
            last_row: r1.max(r2),
            last_col: c1.max(c2),
        })
    }
}

/// A `list` data validation of a sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListValidation {
    /// Space-separated cell ranges the validation applies to.
    pub sqref: String,
    /// Formula (`Sheet!$B$1:$B$5`, `INDIRECT(..)`) or a literal `"a,b"`.
    pub formula: String,
}

/// A value Excel cached for a cell of an external workbook
/// (`xl/externalLinks/externalLinkN.xml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalValue {
    /// Raw `<v>` text.
    Number(String),
    Text(String),
    Bool(bool),
    /// Error literal, e.g. `#N/A`.
    Error(String),
}

/// Cached cells of the external workbooks: (book number, lower-case sheet
/// name) -> cell address -> value. Book numbers are 1-based, in the order of
/// `<externalReferences>`, which is the `[n]` of formulas.
type ExternalCache = HashMap<(usize, String), HashMap<String, ExternalValue>>;

#[derive(Debug)]
pub struct Workbook {
    path: PathBuf,
    sheets: Vec<(String, String)>,
    shared: Vec<String>,
    styles: Styles,
    names: names::DefinedNames,
    externals: ExternalCache,
}

/// Resolves `target` relative to the directory of the part `base`.
pub(crate) fn resolve_target(base: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_owned();
    }
    let mut segs: Vec<&str> = base.split('/').collect();
    segs.pop();
    for seg in target.split('/') {
        match seg {
            "." | "" => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    segs.join("/")
}

/// Opens a workbook and reads its (small) metadata: sheet list and shared
/// strings. Sheet contents are read lazily.
///
/// # Errors
/// Fails if the file is not a readable xlsx.
pub fn open(path: &Path) -> Result<Workbook, XlsxError> {
    let workbook = read_part(path, "xl/workbook.xml")?;
    let rels = parse_rels(&read_part(path, "xl/_rels/workbook.xml.rels")?)?;
    let (sheets, external_parts) = sheet_parts(&workbook, &rels.targets)?;
    let mut externals = ExternalCache::new();
    for (i, part) in external_parts.iter().enumerate() {
        parts::read_external_link(path, part, i + 1, &mut externals)?;
    }
    let shared = rels
        .shared
        .map(|t| parts::read_shared_strings(path, &t))
        .transpose()?
        .unwrap_or_default();
    let styles = rels
        .styles
        .map(|t| read_part(path, &t).and_then(|xml| Styles::parse(&xml)))
        .transpose()?
        .unwrap_or_default();
    Ok(Workbook {
        path: path.to_owned(),
        sheets,
        shared,
        styles,
        names: names::parse(&workbook)?,
        externals,
    })
}

impl Workbook {
    /// Names of the source sheets, including those omitted from exports.
    pub fn sheet_names(&self) -> impl Iterator<Item = &str> {
        self.sheets.iter().map(|(name, _)| name.as_str())
    }
    #[must_use]
    pub fn number_format(&self, style: u32) -> export_model::number_format::NumberFormat {
        self.styles.number_format(style)
    }
    #[must_use]
    pub fn has_sheet(&self, name: &str) -> bool {
        self.sheet_index(name).is_some()
    }

    /// Solid fill colour (`fgColor rgb`, e.g. `"FFCCFFCC"`) of a cell style.
    #[must_use]
    pub fn fill_rgb(&self, style: u32) -> Option<String> {
        self.styles.fill_rgb(style)
    }

    /// Is `style` a valid cell style index of the workbook?
    #[must_use]
    pub fn has_style(&self, style: u32) -> bool {
        self.styles.knows(style)
    }

    /// Fill colour key of a cell style: `rgb` or `"theme:<n>:<tint>"`.
    #[must_use]
    pub fn fill_key(&self, style: u32) -> Option<String> {
        self.styles.fill_key(style)
    }

    /// The value Excel cached for `addr` (`F29`, no `$`) of `sheet` in
    /// external workbook number `book` (the `n` of `[n]`). `None` if the cache
    /// has no such cell (an empty source cell has no `<v>`).
    #[must_use]
    pub fn external_value(&self, book: usize, sheet: &str, addr: &str) -> Option<&ExternalValue> {
        self.externals
            .get(&(book, sheet.to_lowercase()))?
            .get(&addr.to_ascii_uppercase())
    }

    /// Workbook-scope defined names (name -> reference); `#REF!` definitions
    /// are skipped.
    #[must_use]
    pub fn defined_names(&self) -> &HashMap<String, String> {
        &self.names.global
    }

    /// The names a formula on `sheet` sees, lower-cased -> reference: the
    /// workbook-scope ones, overridden by the sheet's own.
    #[must_use]
    pub fn names_of(&self, sheet: &str) -> HashMap<String, String> {
        let own = self
            .sheet_index(sheet)
            .and_then(|i| self.names.local.get(&i));
        self.names
            .global
            .iter()
            .chain(own.into_iter().flatten())
            .map(|(n, r)| (n.to_lowercase(), r.clone()))
            .collect()
    }

    /// Sheet names compare case-insensitively, as in Excel.
    fn sheet_index(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.sheets
            .iter()
            .position(|(n, _)| n.to_lowercase() == name)
    }

    fn part_of(&self, name: &str) -> Result<&str, XlsxError> {
        self.sheet_index(name)
            .and_then(|i| self.sheets.get(i))
            .map(|(_, p)| p.as_str())
            .ok_or_else(|| XlsxError::SheetNotFound(name.to_owned()))
    }

    /// Like [`Workbook::sheet_rows`], but a formula cell without a cached
    /// value is also yielded (with an empty `value`). Used for the model
    /// tables, where every formula must survive.
    ///
    /// # Errors
    /// Same as [`Workbook::sheet_rows`].
    pub fn sheet_rows_typed(&self, name: &str) -> Result<Rows<'_>, XlsxError> {
        let mut rows = self.rows(name, false)?;
        rows.parser.keep.empty_formulas = true;
        Ok(rows)
    }

    /// Streams the non-empty rows of a sheet in document order.
    ///
    /// # Errors
    /// Fails if the sheet does not exist or cannot be opened; read errors
    /// surface through the iterator.
    pub fn sheet_rows(&self, name: &str) -> Result<Rows<'_>, XlsxError> {
        self.rows(name, false)
    }

    /// Like [`Workbook::sheet_rows`], but empty cells that carry a style are
    /// also yielded (with an empty `value`), so their fill can be read.
    ///
    /// # Errors
    /// Same as [`Workbook::sheet_rows`].
    pub fn sheet_rows_styled(&self, name: &str) -> Result<Rows<'_>, XlsxError> {
        self.rows(name, true)
    }

    fn rows(&self, name: &str, keep_styled_empty: bool) -> Result<Rows<'_>, XlsxError> {
        let reader = entry::xml_reader(entry::open_entry(&self.path, self.part_of(name)?)?);
        let mut parser = CellParser::new(&self.shared);
        parser.keep.styled_empty = keep_styled_empty;
        Ok(Rows {
            reader,
            buf: Vec::new(),
            parser,
            done: false,
            closed: false,
        })
    }

    /// Merged cell ranges (`<mergeCells>`) of a sheet.
    ///
    /// # Errors
    /// Fails on a missing sheet or malformed XML.
    pub fn merged_ranges(&self, name: &str) -> Result<Vec<MergeRange>, XlsxError> {
        parts::merged_ranges(&self.path, self.part_of(name)?)
    }

    /// `list` data validations of a sheet (both classic and `x14` ones).
    ///
    /// # Errors
    /// Fails on a missing sheet or malformed XML.
    pub fn list_validations(&self, name: &str) -> Result<Vec<ListValidation>, XlsxError> {
        parts::list_validations(&self.path, self.part_of(name)?)
    }
}

#[cfg(test)]
mod tests;
