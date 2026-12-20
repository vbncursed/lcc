//! Data validations: lists that point at removed sheets become literal lists
//! (values read from the original package) when they fit; the rest is dropped.

use std::collections::HashMap;

use xlcalc::addr::col_to_index;
use xlcalc::{Expr, RangeKind};

use super::ExportTemplateError;
use super::manifest::is_kept;
use super::refs::leaves_kept;
use super::rows::{ALL_CUT, ANCHOR_CUT, FORMULA_CUT, RowCut};
use super::xml::{Child, attr_value, attrs_of, esc_text, split, tag, text_of};
use crate::xlsx::{CellKind, Workbook, XlsxError};

/// Text of the cells of a sheet by (column, row).
type CellTexts = HashMap<(u32, u32), String>;

/// Longest literal list Excel accepts.
const MAX_LITERAL: usize = 255;
/// Largest source range worth reading.
const MAX_CELLS: u32 = 5_000;

/// One validation, classic or `x14`, in classic terms.
#[derive(Debug)]
pub(super) struct Validation {
    attrs: Vec<(String, String)>,
    sqref: String,
    formula1: Option<String>,
    formula2: Option<String>,
}

impl Validation {
    /// From a classic `<dataValidation>`.
    pub fn classic(raw: &str) -> Result<Self, ExportTemplateError> {
        let doc = split(raw)?;
        let mut attrs = attrs_of(doc.head)?;
        let sqref = take(&mut attrs, "sqref").unwrap_or_default();
        let mut v = Self {
            attrs,
            sqref,
            formula1: None,
            formula2: None,
        };
        for c in &doc.children {
            v.take_formula(c)?;
        }
        Ok(v)
    }

    /// From an `<x14:dataValidation>` (formulas in `xm:f`, range in `xm:sqref`).
    pub fn x14(raw: &str) -> Result<Self, ExportTemplateError> {
        let doc = split(raw)?;
        let mut v = Self {
            attrs: attrs_of(doc.head)?,
            sqref: String::new(),
            formula1: None,
            formula2: None,
        };
        for c in &doc.children {
            if !v.take_formula(c)? && c.local() == "sqref" {
                v.sqref = text_of(c.raw)?;
            }
        }
        Ok(v)
    }

    /// Stores a `formula1`/`formula2` child; `false` for any other element.
    fn take_formula(&mut self, c: &Child<'_>) -> Result<bool, ExportTemplateError> {
        match c.local() {
            "formula1" => self.formula1 = Some(text_of(c.raw)?),
            "formula2" => self.formula2 = Some(text_of(c.raw)?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// This validation after the rows `cut` are removed from their sheet,
    /// its formulas rebased to the new top-left cell; `Err` says why nothing
    /// is left of it.
    pub fn cut(mut self, cut: &RowCut<'_>, own: &str) -> Result<Self, String> {
        let old = std::mem::take(&mut self.sqref);
        let why = |why: &str| format!("data validation {old}: {why}");
        self.sqref = cut.sqref(own, &old).ok_or_else(|| why(ALL_CUT))?;
        let shift = cut.anchor_shift(own, &old).ok_or_else(|| why(ANCHOR_CUT))?;
        for f in [&mut self.formula1, &mut self.formula2]
            .into_iter()
            .flatten()
        {
            *f = cut
                .rebased(own, f, shift)
                .ok()
                .filter(|m| !m.contains("#REF!"))
                .ok_or_else(|| why(FORMULA_CUT))?;
        }
        Ok(self)
    }

    fn render(&self, formula1: Option<&str>) -> String {
        let mut attrs = self.attrs.clone();
        attrs.push(("sqref".to_owned(), self.sqref.clone()));
        let mut out = tag("dataValidation", &attrs, false);
        if let Some(f) = formula1 {
            out.push_str(&format!("<formula1>{}</formula1>", esc_text(f)));
        }
        if let Some(f) = &self.formula2 {
            out.push_str(&format!("<formula2>{}</formula2>", esc_text(f)));
        }
        out.push_str("</dataValidation>");
        out
    }
}

fn take(attrs: &mut Vec<(String, String)>, key: &str) -> Option<String> {
    let i = attrs.iter().position(|(k, _)| k == key)?;
    Some(attrs.remove(i).1)
}

/// Reads list sources from the original workbook.
pub(super) struct ListResolver<'a> {
    wb: &'a Workbook,
    kept: &'a [&'a str],
    /// Sheet -> (column, row) -> text, for sheets read so far.
    cache: HashMap<String, CellTexts>,
}

impl<'a> ListResolver<'a> {
    pub fn new(wb: &'a Workbook, kept: &'a [&'a str]) -> Self {
        Self {
            wb,
            kept,
            cache: HashMap::new(),
        }
    }

    /// The classic markup for `v`, or `None` when it cannot be kept.
    /// `names` are the defined names visible on the validation's sheet.
    pub fn resolve(
        &mut self,
        v: &Validation,
        names: &HashMap<String, String>,
    ) -> Result<Option<String>, ExportTemplateError> {
        let is_list = attr_value(&v.attrs, "type") == Some("list");
        let Some(f1) = v.formula1.as_deref() else {
            return Ok(Some(v.render(None)));
        };
        if is_list {
            return Ok(self.list(f1, names)?.map(|f| v.render(Some(&f))));
        }
        let local_only = [Some(f1), v.formula2.as_deref()]
            .into_iter()
            .flatten()
            .all(|f| !f.to_uppercase().contains("INDIRECT") && !leaves_kept(f, self.kept));
        Ok(local_only.then(|| v.render(Some(f1))))
    }

    /// New `formula1` for a list, or `None` to drop the validation.
    fn list(
        &mut self,
        f1: &str,
        names: &HashMap<String, String>,
    ) -> Result<Option<String>, ExportTemplateError> {
        let f = f1.trim().trim_start_matches('=');
        if f.starts_with('"') {
            return Ok(Some(f.to_owned()));
        }
        let Ok(sub) = xlcalc::substitute_names(f, &|n| names.get(&n.to_lowercase()).cloned())
        else {
            return Ok(None);
        };
        let Ok(expr) = xlcalc::parse(&sub) else {
            return Ok(None);
        };
        let Some((sheet, from, to)) = cell_block(&expr) else {
            return Ok(None);
        };
        match sheet {
            None => Ok(Some(sub)),
            Some(s) if is_kept(self.kept, &s) => Ok(Some(sub)),
            Some(s) => self.literal(&s, from, to),
        }
    }

    fn literal(
        &mut self,
        sheet: &str,
        from: (u32, u32),
        to: (u32, u32),
    ) -> Result<Option<String>, ExportTemplateError> {
        let (c1, c2) = (from.0.min(to.0), from.0.max(to.0));
        let (r1, r2) = (from.1.min(to.1), from.1.max(to.1));
        if (c1 != c2 && r1 != r2) || (c2 - c1 + 1) * (r2 - r1 + 1) > MAX_CELLS {
            return Ok(None);
        }
        let Some(cells) = self.sheet_cells(sheet)? else {
            return Ok(None);
        };
        let items: Vec<&str> = (c1..=c2)
            .flat_map(|c| (r1..=r2).map(move |r| (c, r)))
            .filter_map(|k| cells.get(&k))
            .map(String::as_str)
            .collect();
        if items.iter().any(|t| t.contains([',', '"'])) {
            return Ok(None);
        }
        let list = items.join(",");
        if items.is_empty() || list.chars().count() > MAX_LITERAL - 2 {
            return Ok(None);
        }
        Ok(Some(format!("\"{list}\"")))
    }

    fn sheet_cells(&mut self, sheet: &str) -> Result<Option<&CellTexts>, ExportTemplateError> {
        let key = sheet.to_lowercase();
        if !self.cache.contains_key(&key) {
            if !self.wb.has_sheet(sheet) {
                return Ok(None);
            }
            let cells = read_cells(self.wb, sheet)?;
            self.cache.insert(key.clone(), cells);
        }
        Ok(self.cache.get(&key))
    }
}

/// The display text of every non-empty, non-error cell of `sheet`.
fn read_cells(wb: &Workbook, sheet: &str) -> Result<CellTexts, ExportTemplateError> {
    let mut cells = HashMap::new();
    for row in wb.sheet_rows(sheet)? {
        for c in row.map_err(|e: XlsxError| e)? {
            if c.kind != CellKind::Error
                && !c.value.is_empty()
                && let Some(col) = col_to_index(&c.col)
            {
                cells.insert((col, c.row), c.display_text());
            }
        }
    }
    Ok(cells)
}

type CellBlock = (Option<String>, (u32, u32), (u32, u32));

/// The sheet and corners of a plain cell or cell-range expression.
fn cell_block(expr: &Expr) -> Option<CellBlock> {
    match expr {
        Expr::Ref(r) => Some((r.sheet.clone(), (r.col, r.row), (r.col, r.row))),
        Expr::Range(r) => match &r.kind {
            RangeKind::Cells { from, to } => {
                Some((r.sheet.clone(), (from.col, from.row), (to.col, to.row)))
            }
            _ => None,
        },
        _ => None,
    }
}
