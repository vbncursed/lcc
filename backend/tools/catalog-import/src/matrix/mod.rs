//! Parses the PAT application matrix workbook into the JSON document stored
//! in `pat_matrix` (blocks of tables, headings and notes per sheet).

use std::path::Path;

use serde_json::{Value, json};

use crate::xlsx::{self, Workbook, XlsxError};

mod grid;
use grid::Grid;

/// Sheet name -> id; the table of contents (`МП ПАТ`) is not listed, so it is skipped.
const SHEETS: [(&str, &str); 6] = [
    ("1 Матрица сред по ГОСТ", "media"),
    ("2 Матрица по регионам", "regions"),
    ("3 Системные требования", "requirements"),
    ("4 Общие характеристики", "characteristics"),
    ("5 Объекты проектирования", "scope"),
    ("6 Особые требования Компании", "company"),
];
const REGIONS: &str = "regions";
const REGIONS_HEADER_ROWS: usize = 2;
const HEADER_FILL: &str = "FF1F4E78";

#[derive(Debug, thiserror::Error)]
pub enum MatrixError {
    #[error(transparent)]
    Xlsx(#[from] XlsxError),
    #[error("cell {cell}: unrecognised fill `{fill}`")]
    UnknownFill { cell: String, fill: String },
}

/// Reads the matrix workbook at `path` into `{"sheets": [...]}`.
///
/// # Errors
/// Fails on an unreadable workbook, a missing sheet or, on the regions
/// sheet, a data cell whose fill is not one of the three known tones.
pub fn parse(path: &Path) -> Result<Value, MatrixError> {
    parse_with_notes(path).map(|(v, _)| v)
}

/// Like [`parse`], also returning what was left out (text under merged cells).
///
/// # Errors
/// Same as [`parse`].
pub fn parse_with_notes(path: &Path) -> Result<(Value, Vec<String>), MatrixError> {
    let wb = xlsx::open(path)?;
    let mut notes = Vec::new();
    let sheets = SHEETS
        .iter()
        .map(|&(name, id)| {
            if !wb.has_sheet(name) {
                return Err(XlsxError::SheetNotFound(name.to_owned()).into());
            }
            sheet(&wb, name, id, &mut notes)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((json!({ "sheets": sheets }), notes))
}

/// Consecutive filled rows, or (for the regions table) several of them.
struct Group {
    rows: Vec<u32>,
    cols: (u32, u32),
    /// Text of the only non-blank cell, if it is the only one.
    single: Option<String>,
}

fn sheet(
    wb: &Workbook,
    name: &str,
    id: &str,
    notes: &mut Vec<String>,
) -> Result<Value, MatrixError> {
    let grid = Grid::read(wb, name)?;
    let covered = grid.covered_text();
    if !covered.is_empty() {
        notes.push(format!(
            "{name}: text in merged cells was not read ({})",
            covered.join(", ")
        ));
    }
    let filled = grid.filled_rows();
    let Some(&first) = filled.first() else {
        return Ok(json!({ "id": id, "title": "", "blocks": [] }));
    };
    let title_end = grid.span_of((first, grid.first_text_col(first))).0;
    let mut groups = grid.groups(filled.range(title_end + 1..));
    if id == REGIONS {
        groups = fuse_tables(groups);
    }
    let blocks = groups
        .iter()
        .map(|g| grid.block(g, id == REGIONS))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
        "id": id,
        "title": grid.text_at((first, grid.first_text_col(first))),
        "blocks": blocks
    }))
}

/// Regions: blank rows inside the table are not separators, and neither is a
/// footnote; a heading starts the next table.
// shortcut: footnotes (`*`) do not split a table, as before; if two tables are
// ever separated only by a footnote, split there too.
fn fuse_tables(groups: Vec<Group>) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let mut open: Option<usize> = None;
    for g in groups {
        match (&g.single, open) {
            (None, Some(i)) => {
                let table = &mut out[i];
                table.rows.extend(g.rows);
                table.cols = (table.cols.0.min(g.cols.0), table.cols.1.max(g.cols.1));
            }
            (None, None) => {
                open = Some(out.len());
                out.push(g);
            }
            (Some(text), _) => {
                if !text.starts_with('*') {
                    open = None;
                }
                out.push(g);
            }
        }
    }
    out
}
