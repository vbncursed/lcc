//! The workbook model as catalog tables of typed cells and formulas.
//!
//! Cell encoding: number -> JSON number, text -> string, boolean -> bool,
//! error -> `{"e": "#N/A"}`, formula -> `{"f": "<text>", "v": <cached value
//! in the same encoding, or null>}`. Row: `{"_row": n, "<COL>": cell}`; empty
//! cells are omitted.

mod external;
mod formula;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Number, Value, json};
use xlcalc::ParseError;

use formula::formula_cell;

use crate::report::Report;
use crate::shared_formulas::{Masters, SharedError};
use crate::xlsx::{Cell, CellKind, Workbook, XlsxError};

/// Sheets that make up the calculation model (table name = sheet name).
pub const MODEL_SHEETS: [&str; 24] = [
    "0. Инструкция",
    "1. Паспорт",
    "2. Модель",
    "Вариативность СМ",
    "3.1 Расчет САРЕХ ПАТ",
    "3.2 Расчет САРЕХ Сталь",
    "4.1 Расчет ОРЕХ ПАТ",
    "4.2 Расчет ОРЕХ Сталь",
    "5.1 САРЕХ ПАТ",
    "5.2 САРЕХ Сталь",
    "6.1 ОРЕХ ПАТ",
    "6.2 ОРЕХ Сталь",
    "7.1 Прочие ПАТ",
    "7.2 Прочие Сталь",
    "8.1 СЖЦ ПАТ",
    "8.2 СЖЦ Сталь",
    "БД САРЕХ ПАТ",
    "БД САРЕХ Сталь",
    "БД ОРЕХ ПАТ",
    "БД ОРЕХ сталь",
    "Ценовые предпосылки",
    "Нормативы",
    "Стоимость ПАТ 06.2026",
    "Сборник расценок",
];

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error(transparent)]
    Xlsx(#[from] XlsxError),
    #[error("{sheet}!{cell}: defined name `{name}` has no usable definition")]
    UnresolvedName {
        sheet: String,
        cell: String,
        name: String,
    },
    #[error("{sheet}!{cell}: unsupported function {function}")]
    Unsupported {
        sheet: String,
        cell: String,
        function: String,
    },
    #[error("{sheet}!{cell}: {why}")]
    Syntax {
        sheet: String,
        cell: String,
        why: String,
    },
    #[error("{sheet}!{cell}: formula references sheet `{target}`, which is not imported")]
    ReferencesSkippedSheet {
        sheet: String,
        cell: String,
        target: String,
    },
    #[error("{sheet}!{cell}: shared formula child lies outside its group range")]
    SharedChildOutsideRange { sheet: String, cell: String },
    #[error("{sheet}!{cell}: shared string index is missing or out of range")]
    BadSharedStringIndex { sheet: String, cell: String },
    #[error("{sheet}!{cell}: {source}")]
    Shared {
        sheet: String,
        cell: String,
        source: SharedError,
    },
    #[error("{sheet}!{cell}: `{value}` is not a finite number")]
    BadNumber {
        sheet: String,
        cell: String,
        value: String,
    },
}

/// Reads every model sheet.
///
/// # Errors
/// [`XlsxError::SheetNotFound`] for an absent sheet; any other variant for an
/// unreadable sheet or a formula the evaluator cannot take.
pub fn extract(
    wb: &Workbook,
    report: &mut Report,
) -> Result<BTreeMap<String, Vec<Value>>, ModelError> {
    extract_sheets(wb, report, &MODEL_SHEETS)
}

/// [`extract`] for a chosen set of sheets (tests use a subset).
///
/// # Errors
/// Same as [`extract`].
pub fn extract_sheets(
    wb: &Workbook,
    report: &mut Report,
    sheets: &[&str],
) -> Result<BTreeMap<String, Vec<Value>>, ModelError> {
    if let Some(missing) = sheets.iter().find(|s| !wb.has_sheet(s)) {
        return Err(XlsxError::SheetNotFound((*missing).to_owned()).into());
    }
    let imported: HashSet<String> = sheets.iter().map(|s| s.to_lowercase()).collect();
    let mut tables = BTreeMap::new();
    for &sheet in sheets {
        let names = Names {
            by_lower: wb.names_of(sheet),
        };
        tables.insert(
            sheet.to_owned(),
            extract_sheet(wb, sheet, (&names, &imported), report)?,
        );
    }
    Ok(tables)
}

fn extract_sheet(
    wb: &Workbook,
    sheet: &str,
    (names, imported): (&Names, &HashSet<String>),
    report: &mut Report,
) -> Result<Vec<Value>, ModelError> {
    let mut masters = Masters::default();
    let mut rows = Vec::new();
    for row in wb.sheet_rows_typed(sheet)? {
        let row = row.map_err(|e| row_error(sheet, e))?;
        let state = (&mut masters, &mut *report);
        rows.push(Value::Object(row_object(
            sheet,
            row,
            state,
            (wb, names, imported),
        )?));
    }
    Ok(rows)
}

fn row_error(sheet: &str, e: XlsxError) -> ModelError {
    match e {
        XlsxError::BadSharedString { cell } => ModelError::BadSharedStringIndex {
            sheet: sheet.to_owned(),
            cell,
        },
        e => e.into(),
    }
}

/// One row as a JSON object: `_row` and a value per column letter.
fn row_object(
    sheet: &str,
    row: Vec<Cell>,
    (masters, report): (&mut Masters, &mut Report),
    ctx: (&Workbook, &Names, &HashSet<String>),
) -> Result<Map<String, Value>, ModelError> {
    let mut m = Map::with_capacity(row.len() + 1);
    m.insert(
        "_row".to_owned(),
        Value::from(row.first().map_or(0, |c| c.row)),
    );
    for c in row {
        let at = Site { sheet, cell: &c };
        let value = cell_value(&at, masters, ctx, report)?;
        m.insert(c.col, value);
    }
    Ok(m)
}

fn cell_value(
    at: &Site<'_>,
    masters: &mut Masters,
    ctx: (&Workbook, &Names, &HashSet<String>),
    report: &mut Report,
) -> Result<Value, ModelError> {
    let c = at.cell;
    if c.formula.is_some() || c.shared.is_some() {
        formula_cell(at, masters, ctx, report)
    } else if c.value.is_empty() && c.kind == CellKind::Number {
        // `sheet_rows_typed` yields an empty number cell only for a
        // formula cell without text or cache (array/data-table helper).
        Ok(json!({ "e": "#N/A" }))
    } else {
        value(at, c)
    }
}

/// A cell and its sheet, for error messages.
struct Site<'a> {
    sheet: &'a str,
    cell: &'a Cell,
}

impl Site<'_> {
    fn sheet(&self) -> String {
        self.sheet.to_owned()
    }

    fn addr(&self) -> String {
        self.cell.reference()
    }
}

fn parse_error(at: &Site<'_>, e: ParseError) -> ModelError {
    match e {
        ParseError::UnsupportedFunction(function) => ModelError::Unsupported {
            sheet: at.sheet(),
            cell: at.addr(),
            function,
        },
        e @ (ParseError::Syntax { .. } | ParseError::Arity { .. }) => ModelError::Syntax {
            sheet: at.sheet(),
            cell: at.addr(),
            why: e.to_string(),
        },
    }
}

/// The typed value of a cell (a constant, or the cached result of a formula).
fn value(at: &Site<'_>, c: &Cell) -> Result<Value, ModelError> {
    Ok(match c.kind {
        CellKind::Text => Value::String(c.value.clone()),
        CellKind::Bool => Value::Bool(matches!(c.value.trim(), "1" | "true")),
        CellKind::Error => json!({ "e": if c.value.is_empty() { "#N/A" } else { &c.value } }),
        CellKind::Number => number(&c.value).ok_or_else(|| ModelError::BadNumber {
            sheet: at.sheet(),
            cell: at.addr(),
            value: c.value.clone(),
        })?,
    })
}

/// JSON number of a raw `<v>` text; whole values are written as integers.
fn number(raw: &str) -> Option<Value> {
    let f = raw.trim().parse::<f64>().ok().filter(|f| f.is_finite())?;
    if f.fract() == 0.0 && f.abs() < 9.0e15 {
        // Exact: whole and below 2^53.
        #[allow(clippy::cast_possible_truncation)]
        return Some(Value::from(f as i64));
    }
    Number::from_f64(f).map(Value::Number)
}

/// Defined names visible on one sheet, matched case-insensitively as Excel does.
struct Names {
    by_lower: HashMap<String, String>,
}

impl Names {
    /// Substitutes defined names; a name without a usable definition is an
    /// error.
    fn apply(&self, at: &Site<'_>, formula: &str) -> Result<String, ModelError> {
        let unknown = RefCell::new(None::<String>);
        let out = xlcalc::substitute_names(formula, &|name| {
            let hit = self.by_lower.get(&name.to_lowercase()).cloned();
            if hit.is_none() {
                unknown.borrow_mut().get_or_insert_with(|| name.to_owned());
            }
            hit
        })
        .map_err(|e| parse_error(at, e))?;
        match unknown.into_inner() {
            Some(name) => Err(ModelError::UnresolvedName {
                sheet: at.sheet(),
                cell: at.addr(),
                name,
            }),
            None => Ok(out),
        }
    }
}
