//! Assembling a [`CalcModel`] from catalog tables.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use export_model::{ExportTemplate, tables::from_rows};
use proto::catalog::v1::Snapshot;
use serde_json::Value as Json;
use xlcalc::{ExcelError, ModelBuilder, SheetId, Value, addr::col_to_index};

use super::{
    BINDING_TABLE, CalcModel, EXPORT_CELLS_TABLE, EXPORT_TEMPLATE_TABLE, MAIN_SHEET, RESULTS_TABLE,
    binding::{parse_binding, parse_result},
    calc::Variant,
};
use crate::error::CalcError;

/// Feeds table rows one by one into the builder; both constructors use it.
struct Loader {
    builder: ModelBuilder,
    sheets: HashMap<String, SheetId>,
    declared: HashSet<String>,
    binding_rows: Vec<Json>,
    result_rows: Vec<Json>,
    template_rows: Vec<Json>,
    export_cells_rows: Vec<Json>,
}

fn gap(sheet: &str, row: impl std::fmt::Display, why: impl std::fmt::Display) -> CalcError {
    CalcError::CatalogGap(format!("model table {sheet} row {row}: {why}"))
}

/// Cell JSON -> value; `None` for an empty cell.
fn plain(v: &Json) -> Result<Option<Value>, String> {
    match v {
        Json::Null => Ok(None),
        Json::Bool(b) => Ok(Some(Value::Bool(*b))),
        Json::Number(n) => n
            .as_f64()
            .map(|n| Some(Value::Number(n)))
            .ok_or_else(|| "number out of range".to_owned()),
        Json::String(s) => Ok(Some(Value::Text(s.clone()))),
        Json::Object(o) => error_cell(o).map(Some),
        Json::Array(_) => Err("unexpected array".to_owned()),
    }
}

/// `{"e": "#N/A"}` -> an error value.
fn error_cell(o: &serde_json::Map<String, Json>) -> Result<Value, String> {
    let e = o
        .get("e")
        .and_then(Json::as_str)
        .ok_or("unknown cell object")?;
    ExcelError::from_str(e)
        .map(Value::Error)
        .ok_or_else(|| format!("unknown error {e}"))
}

/// The `_row` field: a whole number within the sheet's row range.
fn row_number(obj: &serde_json::Map<String, Json>) -> Option<u32> {
    let n = obj
        .get("_row")
        .and_then(Json::as_f64)
        .filter(|n| n.fract() == 0.0 && (1.0..=1_048_576.0).contains(n))?;
    // n is whole and filtered to 1..=1_048_576 above, so it fits u32 exactly.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(n as u32)
}

impl Loader {
    fn new(names: impl Iterator<Item = impl AsRef<str>>) -> Self {
        let mut loader = Self {
            builder: ModelBuilder::new(),
            sheets: HashMap::new(),
            declared: HashSet::new(),
            binding_rows: Vec::new(),
            result_rows: Vec::new(),
            template_rows: Vec::new(),
            export_cells_rows: Vec::new(),
        };
        // All sheets first, so that cross-sheet references resolve.
        for name in names {
            let name = name.as_ref();
            loader.declared.insert(name.to_owned());
            if !name.starts_with("__") {
                let id = loader.builder.add_sheet(name);
                loader.sheets.insert(name.to_owned(), id);
            }
        }
        loader
    }

    fn row(&mut self, table: &str, row: &Json) -> Result<(), CalcError> {
        match table {
            BINDING_TABLE => self.binding_rows.push(row.clone()),
            RESULTS_TABLE => self.result_rows.push(row.clone()),
            EXPORT_TEMPLATE_TABLE => self.template_rows.push(row.clone()),
            EXPORT_CELLS_TABLE => self.export_cells_rows.push(row.clone()),
            t if t.starts_with("__") => {}
            _ => self.cells(table, row)?,
        }
        Ok(())
    }

    fn cells(&mut self, table: &str, row: &Json) -> Result<(), CalcError> {
        let sheet = *self
            .sheets
            .get(table)
            .ok_or_else(|| gap(table, "?", "unknown table"))?;
        let obj = row
            .as_object()
            .ok_or_else(|| gap(table, "?", "not an object"))?;
        let row_no = row_number(obj).ok_or_else(|| gap(table, "?", "missing or invalid _row"))?;
        for (col, cell) in obj.iter().filter(|(k, _)| *k != "_row") {
            self.column(table, (sheet, row_no), (col, cell))?;
        }
        Ok(())
    }

    fn column(
        &mut self,
        table: &str,
        (sheet, row_no): (SheetId, u32),
        (col, cell): (&str, &Json),
    ) -> Result<(), CalcError> {
        let col_no =
            col_to_index(col).ok_or_else(|| gap(table, row_no, format!("unknown column {col}")))?;
        self.cell(sheet, (col_no, row_no), cell)
            .map_err(|why| gap(table, row_no, format!("{col}: {why}")))
    }

    fn cell(&mut self, sheet: SheetId, (col, row): (u32, u32), cell: &Json) -> Result<(), String> {
        if let Some(formula) = cell.as_object().and_then(|o| o.get("f")) {
            let text = formula.as_str().ok_or("formula is not a string")?;
            let cached = match cell.get("v") {
                Some(v) => plain(v)?,
                None => None,
            };
            return self
                .builder
                .set_formula(sheet, col, row, text, cached)
                .map_err(|e| format!("formula {text:?}: {e}"));
        }
        if let Some(value) = plain(cell)? {
            self.builder.set_constant(sheet, col, row, value);
        }
        Ok(())
    }

    /// The export template: both tables or neither.
    fn template(&self) -> Result<Option<Arc<ExportTemplate>>, CalcError> {
        let (has_parts, has_cells) = (
            self.declared.contains(EXPORT_TEMPLATE_TABLE),
            self.declared.contains(EXPORT_CELLS_TABLE),
        );
        if !has_parts && !has_cells {
            return Ok(None);
        }
        if has_parts != has_cells {
            return Err(CalcError::CatalogGap(
                "export tables: one of the two tables is missing".to_owned(),
            ));
        }
        from_rows(&self.template_rows, &self.export_cells_rows)
            .map(|t| Some(Arc::new(t)))
            .map_err(|e| CalcError::CatalogGap(e.to_string()))
    }

    fn finish(self) -> Result<CalcModel, CalcError> {
        let missing: Vec<&str> = [MAIN_SHEET, BINDING_TABLE, RESULTS_TABLE]
            .into_iter()
            .filter(|t| !self.declared.contains(*t))
            .collect();
        if !missing.is_empty() {
            return Err(CalcError::CatalogGap(format!(
                "model tables missing: {}",
                missing.join(", ")
            )));
        }
        let main = self.sheets[MAIN_SHEET];
        let bindings = self
            .binding_rows
            .iter()
            .map(parse_binding)
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        let results = self
            .result_rows
            .iter()
            .map(parse_result)
            .collect::<Result<Vec<_>, _>>()?;
        let mut probe = Variant::default();
        let known: HashSet<&str> = results
            .iter()
            .filter(|r| probe.slot_mut(&r.key).is_some())
            .map(|r| r.key.as_str())
            .collect();
        if known.len() != Variant::KEYS || results.len() != Variant::KEYS {
            return Err(CalcError::CatalogGap(format!(
                "model tables missing: {RESULTS_TABLE} must hold exactly the {} result keys",
                Variant::KEYS
            )));
        }
        let template = self.template()?;
        let model = self
            .builder
            .build()
            .map_err(|e| CalcError::CatalogGap(format!("model tables missing: {e}")))?;
        Ok(CalcModel {
            model,
            main,
            bindings,
            results,
            template,
        })
    }
}

impl CalcModel {
    /// Builds the model from tables of typed cells (see the importer's
    /// `model` module for the encoding).
    ///
    /// # Errors
    /// [`CalcError::CatalogGap`] for missing tables, malformed rows,
    /// unparsable formulas or unknown columns.
    pub fn from_tables(tables: &BTreeMap<String, Vec<Json>>) -> Result<Self, CalcError> {
        let mut loader = Loader::new(tables.keys());
        for (name, rows) in tables {
            for row in rows {
                loader.row(name, row)?;
            }
        }
        loader.finish()
    }

    /// Builds the model from a catalog snapshot, converting one row at a
    /// time (no second copy of the tables).
    ///
    /// # Errors
    /// Same as [`from_tables`](Self::from_tables).
    pub fn from_snapshot(snapshot: &Snapshot) -> Result<Self, CalcError> {
        let mut loader = Loader::new(snapshot.tables.keys());
        for (name, table) in &snapshot.tables {
            for row in &table.rows {
                let row = proto::structs::from_struct(row)
                    .map_err(|e| CalcError::CatalogGap(format!("table {name}: {e}")))?;
                loader.row(name, &row)?;
            }
        }
        loader.finish()
    }
}

#[cfg(test)]
mod tests {
    use prost_types::{Struct, Value as PbValue, value::Kind};
    use proto::catalog::v1::Table;

    use super::*;

    #[test]
    fn plain_converts_every_json_kind() {
        use serde_json::json;
        assert_eq!(plain(&json!(null)), Ok(None));
        assert_eq!(plain(&json!(true)), Ok(Some(Value::Bool(true))));
        assert_eq!(plain(&json!(1.5)), Ok(Some(Value::Number(1.5))));
        assert_eq!(plain(&json!("a")), Ok(Some(Value::Text("a".to_owned()))));
        assert!(matches!(
            plain(&json!({"e": "#N/A"})),
            Ok(Some(Value::Error(_)))
        ));
        assert!(plain(&json!({"e": "bogus"})).is_err());
        assert!(plain(&json!({"x": 1})).is_err());
        assert!(plain(&json!([1])).is_err());
    }

    #[test]
    fn snapshot_with_non_finite_number_is_a_catalog_gap() {
        let row = Struct {
            fields: [(
                "n".to_owned(),
                PbValue {
                    kind: Some(Kind::NumberValue(f64::NAN)),
                },
            )]
            .into(),
        };
        let snapshot = Snapshot {
            version: 1,
            tables: [("T".to_owned(), Table { rows: vec![row] })].into(),
        };
        assert!(matches!(
            CalcModel::from_snapshot(&snapshot),
            Err(CalcError::CatalogGap(_))
        ));
    }
}
