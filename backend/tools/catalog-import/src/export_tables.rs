//! Service tables `__export_template` and `__export_cells`: the sanitised
//! export template and its cell manifest (encoding in `export_model::tables`).

use std::collections::BTreeMap;

use export_model::{ExportTemplate, tables};
use serde_json::Value;

pub use export_model::tables::{CELLS_TABLE, TEMPLATE_TABLE};

/// Sheets kept in the template (in this order).
pub const EXPORT_SHEETS: [&str; 11] = [
    "0. Инструкция",
    "1. Паспорт",
    "2. Модель",
    "5.1 САРЕХ ПАТ",
    "5.2 САРЕХ Сталь",
    "6.1 ОРЕХ ПАТ",
    "6.2 ОРЕХ Сталь",
    "7.1 Прочие ПАТ",
    "7.2 Прочие Сталь",
    "8.1 СЖЦ ПАТ",
    "8.2 СЖЦ Сталь",
];

/// The model sheet among [`EXPORT_SHEETS`]: its leftover rows are cut.
pub const MODEL_SHEET: &str = "2. Модель";

/// The two tables of `template`.
///
/// Postgres stores no rows for an empty table, so an empty `__export_cells`
/// would read back as "absent". That cannot happen: the template sheets
/// have thousands of cells, and `export_model::tables::from_rows` rejects a
/// template without cells as malformed anyway. `__manifest` carries the
/// format version (`schema_version`).
#[must_use]
pub fn tables(template: &ExportTemplate) -> BTreeMap<String, Vec<Value>> {
    let (parts, cells) = tables::to_rows(template);
    BTreeMap::from([
        (TEMPLATE_TABLE.to_owned(), parts),
        (CELLS_TABLE.to_owned(), cells),
    ])
}
