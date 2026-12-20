//! Form schema v2 from the «2. Модель» sheet (rows [`FIELD_ROWS`]).

mod classify;
mod dependent;
mod hints;
pub(crate) mod lists;
mod price_hints;
mod series;
mod walk;

use std::ops::RangeInclusive;

use serde_json::{Value, json};

use crate::report::Report;
use crate::xlsx::{Cell, Workbook, XlsxError};
pub use classify::Mode;
use classify::{Fill, Legend, is_number};
use lists::ListResolver;
use walk::Walk;

const MODEL_SHEET: &str = "2. Модель";
/// The rows of the model sheet that hold the form: row 15 is the first group
/// header, 148 the last parameter. A parameter row (number in `A`, label in
/// `B`) below it is an error, not silently left out of the form.
const FIELD_ROWS: RangeInclusive<u32> = 15..=148;
const FIRST_FIELD_ROW: u32 = 16;
const SCHEMA_VERSION: u32 = 2;
const LABEL_COL: &str = "B";

#[derive(Debug, thiserror::Error)]
pub enum FormSchemaError {
    #[error(transparent)]
    Xlsx(#[from] XlsxError),
    #[error("legend cell {cell} is missing or has no fill")]
    LegendMissing { cell: String },
    #[error("legend cells P6 and P8 have the same fill")]
    LegendCollision,
    #[error("cell {cell} has fill `{fill}` which matches neither legend colour")]
    UnknownFill { cell: String, fill: String },
    #[error("row {row} cannot be classified: {why}")]
    Unclassified { row: u32, why: String },
    #[error("row {row} looks like a parameter but lies below the form area (rows 15-148)")]
    FieldBeyondArea { row: u32 },
    #[error("dropdown list at {cell} (`{formula}`) cannot be resolved to options")]
    UnresolvedList { cell: String, formula: String },
    #[error("dropdown INDIRECT at {cell} (`{formula}`) cannot be resolved: {reason}")]
    UnresolvedIndirect {
        cell: String,
        formula: String,
        reason: String,
    },
}

/// The workbook author marks leftover rows with the label «Удалить».
// shortcut: exact label match, extend if the author marks rows differently
fn is_delete_mark(label: &str) -> bool {
    label.trim().to_lowercase() == "удалить"
}

/// Is this row marked as a leftover? The one test behind the schema's skip
/// and the template's cut.
fn is_marked(row: &[Cell]) -> bool {
    is_delete_mark(text(row, LABEL_COL))
}

/// Rows of `sheet` whose label (column B) is the delete mark, anywhere on the
/// sheet: the template cuts them all, the schema skips those in [`FIELD_ROWS`].
///
/// # Errors
/// Fails if the sheet cannot be read.
pub(crate) fn delete_marked_rows(wb: &Workbook, sheet: &str) -> Result<Vec<u32>, XlsxError> {
    let mut rows = Vec::new();
    for row in wb.sheet_rows(sheet)? {
        let row = row?;
        if let Some(first) = row.first()
            && is_marked(&row)
        {
            rows.push(first.row);
        }
    }
    Ok(rows)
}

fn get<'a>(row: &'a [Cell], col: &str) -> Option<&'a Cell> {
    row.iter().find(|c| c.col == col)
}

fn cell<'a>(area: &'a [Vec<Cell>], row: u32, col: &str) -> Option<&'a Cell> {
    area.iter()
        .find(|r| r.first().is_some_and(|c| c.row == row))
        .and_then(|r| get(r, col))
}

fn text<'a>(row: &'a [Cell], col: &str) -> &'a str {
    get(row, col).map_or("", |c| c.value.as_str())
}

/// Where the calculator reads and writes one form field in «2. Модель».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// Field id, e.g. `p37`.
    pub id: String,
    pub mode: Mode,
    /// `number` or `text`, from the cached type of the settable cell (none
    /// for `reference`).
    pub ty: Option<&'static str>,
    /// Cells a value is written to (`input`: C, `override`: D, `series`: ten
    /// cells); empty for `reference`.
    pub set: Vec<String>,
    /// The default cell of an `override` triple.
    pub default: Option<String>,
    /// Cells that hold the value used by the calculation.
    pub effective: Vec<String>,
}

/// Builds `{"schema_version": 2, "fields": [{id, row, group, subgroup, label,
/// hint, mode, kind, options, initial, derived, advanced}]}`. `initial` is
/// `null` for derived (formula) defaults.
///
/// # Errors
/// Fails if the model sheet is missing, the legend cells `P6`/`P8` carry no
/// distinct fills, or a field cell has a fill that is not a legend colour.
pub fn extract(wb: &Workbook, report: &mut Report) -> Result<Value, FormSchemaError> {
    extract_with_bindings(wb, report).map(|(schema, _)| schema)
}

/// [`extract`], plus the cell binding of every field (same order as
/// `fields`), which the model import turns into the `__binding` table.
/// External-workbook formulas are reported by the model import, not here.
///
/// # Errors
/// Same as [`extract`], and a parameter row below [`FIELD_ROWS`] or a dropdown
/// whose list cannot be read.
pub fn extract_with_bindings(
    wb: &Workbook,
    report: &mut Report,
) -> Result<(Value, Vec<Binding>), FormSchemaError> {
    let Area { p6, p8, rows: area } = read_area(wb)?;
    let legend = Legend::read(wb, p6.as_ref(), p8.as_ref())?;
    let mut walk = Walk {
        wb,
        legend: &legend,
        validations: wb.list_validations(MODEL_SHEET)?,
        lists: ListResolver::default(),
        pending: Vec::new(),
    };

    let mut fields: Vec<Value> = Vec::new();
    let mut bindings: Vec<Binding> = Vec::new();
    let mut headers = Headers::default();
    for (pos, row) in area.iter().enumerate() {
        let kind = RowKind::of(row);
        let RowKind::Field(label) = kind else {
            headers.note(kind, row[0].row, report);
            continue;
        };
        let (field, binding) = field_entry(
            &mut walk,
            (&area, pos, fields.len()),
            (label, &headers),
            report,
        )?;
        fields.push(field);
        bindings.push(binding);
    }
    dependent::resolve(wb, &area, &mut fields, walk.pending)?;
    hints::resolve(wb, &area, &mut fields)?;
    price_hints::resolve(wb, &area, &mut fields)?;
    Ok((
        json!({ "schema_version": SCHEMA_VERSION, "fields": fields }),
        bindings,
    ))
}

/// The group and subgroup headers seen so far.
#[derive(Default)]
struct Headers {
    group: String,
    subgroup: String,
}

impl Headers {
    /// Takes in a row that is not a field: a header changes the current
    /// group, a marked row is reported.
    fn note(&mut self, kind: RowKind<'_>, r: u32, report: &mut Report) {
        match kind {
            RowKind::Marked => report
                .notes
                .push(format!("form schema: row {r} skipped (marked «Удалить»)")),
            RowKind::Group(g) => {
                g.clone_into(&mut self.group);
                self.subgroup.clear();
            }
            RowKind::Subgroup(s) => s.clone_into(&mut self.subgroup),
            RowKind::Field(_) | RowKind::Other => {}
        }
    }
}

/// One field of the schema (JSON) and its binding, from the row `area[pos]`.
fn field_entry(
    walk: &mut Walk<'_>,
    (area, pos, index): (&[Vec<Cell>], usize, usize),
    (label, headers): (&str, &Headers),
    report: &mut Report,
) -> Result<(Value, Binding), FormSchemaError> {
    let row = &area[pos];
    let r = row[0].row;
    let next = area
        .get(pos + 1)
        .filter(|n| n[0].row == r + 1)
        .map(Vec::as_slice);
    let mut field = json!({
        "id": format!("p{r}"), "row": r, "group": headers.group,
        "subgroup": headers.subgroup, "label": label,
        "hint": hints::literal(row),
    });
    let (extra, binding) = if series::is_series_caption(row, next) {
        walk.series_field(row, next.unwrap_or_default(), report)?
    } else {
        walk.scalar_field(row, index, report)?
    };
    if let (Some(f), Some(extra)) = (field.as_object_mut(), extra.as_object()) {
        f.extend(extra.clone());
    }
    Ok((field, binding))
}

/// What a row of the field area is.
#[derive(Clone, Copy)]
enum RowKind<'a> {
    /// Marked «Удалить».
    Marked,
    /// A group header: text in `A`, no label.
    Group(&'a str),
    /// A subgroup header: label without a number.
    Subgroup(&'a str),
    /// A parameter with its label.
    Field(&'a str),
    /// Column captions and the shares rows are not parameters.
    Other,
}

impl<'a> RowKind<'a> {
    fn of(row: &'a [Cell]) -> Self {
        if is_marked(row) {
            return Self::Marked;
        }
        let (num_cell, label) = (text(row, "A").trim(), text(row, LABEL_COL).trim());
        match (num_cell.is_empty(), label.is_empty()) {
            (false, true) if !is_number(num_cell) => Self::Group(num_cell),
            (true, false) => Self::Subgroup(label),
            (false, false) if is_number(num_cell) && row[0].row >= FIRST_FIELD_ROW => {
                Self::Field(label)
            }
            _ => Self::Other,
        }
    }
}

struct Area {
    p6: Option<Cell>,
    p8: Option<Cell>,
    rows: Vec<Vec<Cell>>,
}

/// Legend cells `P6`/`P8` and the buffered field area of the model sheet.
///
/// The sheet is small; buffering lets a series caption see the row below it.
/// A parameter row below the area is an error.
fn read_area(wb: &Workbook) -> Result<Area, FormSchemaError> {
    let (mut p6, mut p8, mut area) = (None, None, Vec::new());
    for row in wb.sheet_rows_styled(MODEL_SHEET)? {
        let row = row?;
        let Some(first) = row.first() else { continue };
        let r = first.row;
        if FIELD_ROWS.contains(&r) {
            area.push(row);
        } else {
            note_outside_area(&row, r, (&mut p6, &mut p8))?;
        }
    }
    Ok(Area { p6, p8, rows: area })
}

/// A row outside the field area: a legend cell (`P6`, `P8`) is taken, a
/// parameter below the area is an error.
fn note_outside_area(
    row: &[Cell],
    r: u32,
    (p6, p8): (&mut Option<Cell>, &mut Option<Cell>),
) -> Result<(), FormSchemaError> {
    if r > *FIELD_ROWS.end() {
        refuse_field_beyond_area(row, r)?;
    } else if r == 6 {
        *p6 = get(row, "P").cloned();
    } else if r == 8 {
        *p8 = get(row, "P").cloned();
    }
    Ok(())
}

fn refuse_field_beyond_area(row: &[Cell], r: u32) -> Result<(), FormSchemaError> {
    let label = text(row, LABEL_COL).trim();
    if is_number(text(row, "A").trim()) && !label.is_empty() && !is_marked(row) {
        return Err(FormSchemaError::FieldBeyondArea { row: r });
    }
    Ok(())
}

/// A triple needs a reference-coloured `C` and an input-coloured `D`.
fn triple_mode(
    wb: &Workbook,
    legend: &Legend,
    row: &[Cell],
    r: u32,
) -> Result<Mode, FormSchemaError> {
    let Some(d) = get(row, "D") else {
        return Err(FormSchemaError::Unclassified {
            row: r,
            why: "default/alternative formula in E but no alternative cell D".to_owned(),
        });
    };
    let c_fill = legend.classify(wb, get(row, "C"), &format!("C{r}"))?;
    let d_fill = legend.classify(wb, Some(d), &format!("D{r}"))?;
    if (c_fill, d_fill) == (Fill::Reference, Fill::Input) {
        Ok(Mode::Override)
    } else {
        Err(FormSchemaError::Unclassified {
            row: r,
            why: format!("triple needs reference C and input D, got C={c_fill:?} D={d_fill:?}"),
        })
    }
}
