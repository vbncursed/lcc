//! Mini workbook shared by the model tests: «2. Модель» with the form cells,
//! the result block `H5:M12` and one helper sheet.
#![allow(dead_code, clippy::unwrap_used)]

use std::collections::BTreeMap;

use calc::model::{CalcModel, Outcome};
use proto::catalog::v1::{Snapshot, Table};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub mod catalog;
pub mod export;
pub mod xlsx_read;

pub const MAIN: &str = "2. Модель";

fn split(addr: &str) -> (String, u32) {
    let at = addr.find(|c: char| c.is_ascii_digit()).unwrap();
    (addr[..at].to_owned(), addr[at..].parse().unwrap())
}

/// Groups `(address, cell)` pairs into importer-style rows.
pub fn sheet(cells: &[(&str, Value)]) -> Vec<Value> {
    let mut rows: BTreeMap<u32, Map<String, Value>> = BTreeMap::new();
    for (addr, cell) in cells {
        let (col, row) = split(addr);
        rows.entry(row)
            .or_insert_with(|| Map::from_iter([("_row".to_owned(), json!(row))]))
            .insert(col, cell.clone());
    }
    rows.into_values().map(Value::Object).collect()
}

pub fn f(text: &str) -> Value {
    json!({ "f": text, "v": null })
}

/// Mini model; `h5` is the formula of the ГПАТ capex cell.
pub fn mini_tables_with(h5: &str) -> BTreeMap<String, Vec<Value>> {
    let mut main: Vec<(String, Value)> = vec![
        ("C25".into(), json!(10)),
        ("C26".into(), json!("Север")),
        ("C17".into(), f(r#"C26&"!""#)),
        ("C37".into(), f("C25*2")),
        ("E37".into(), f(r#"IF(D37="",C37,D37)"#)),
        ("H5".into(), f(h5)),
        ("I5".into(), f("H5/2")),
        ("J5".into(), f("H5/4")),
        ("K5".into(), f("H5*2")),
        ("L5".into(), f("K5/2")),
        ("M5".into(), f("K5/4")),
        ("H6".into(), f("E37")),
        ("K6".into(), f("E37+1")),
        ("H11".into(), f("SUM(C51:L51)")),
        ("K11".into(), f("0.5+0.25")),
    ];
    for (i, row) in [(7, 7), (8, 8), (9, 9), (10, 10), (12, 12)] {
        main.push((format!("H{i}"), json!(row)));
        main.push((format!("K{i}"), json!(row + 100)));
    }
    for (i, col) in ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"]
        .iter()
        .enumerate()
    {
        main.push((format!("{col}50"), json!(i + 1)));
        main.push((format!("{col}51"), f(&format!("{col}50*1"))));
    }
    let main: Vec<(&str, Value)> = main.iter().map(|(a, v)| (a.as_str(), v.clone())).collect();
    let series_set: Vec<String> = ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"]
        .iter()
        .map(|c| format!("{c}50"))
        .collect();
    let series_eff: Vec<String> = series_set.iter().map(|a| a.replace("50", "51")).collect();
    let binding = vec![
        json!({"id":"p25","mode":"input","type":"number","set":"C25","effective":"C25"}),
        json!({"id":"p26","mode":"input","type":"text","set":"C26","effective":"C26"}),
        json!({"id":"p17","mode":"reference","effective":"C17"}),
        json!({
            "id":"p37",
            "mode":"override",
            "type":"number",
            "set":"D37",
            "default":"C37",
            "effective":"E37"
        }),
        json!({"id":"p50","mode":"series","type":"number","set":series_set,"effective":series_eff}),
    ];
    let keys = [
        ("capex", "H5", "K5"),
        ("capex_smr", "I5", "L5"),
        ("capex_mtr", "J5", "M5"),
        ("opex", "H6", "K6"),
        ("other_expenses", "H7", "K7"),
        ("other_income", "H8", "K8"),
        ("taxes", "H9", "K9"),
        ("profit_payments", "H10", "K10"),
        ("lcc", "H11", "K11"),
        ("lcc_d", "H12", "K12"),
    ];
    let results = keys
        .iter()
        .map(|(k, p, s)| json!({"key": k, "pat": p, "steel": s}))
        .collect();
    BTreeMap::from([
        (MAIN.to_owned(), sheet(&main)),
        (
            "Данные".to_owned(),
            sheet(&[("A1", f("'2. Модель'!C25*3"))]),
        ),
        ("__binding".to_owned(), binding),
        ("__results".to_owned(), results),
    ])
}

pub fn mini_tables() -> BTreeMap<String, Vec<Value>> {
    mini_tables_with("Данные!A1+E37")
}

pub fn mini() -> CalcModel {
    CalcModel::from_tables(&mini_tables()).unwrap()
}

pub fn params(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

pub fn run(model: &CalcModel, pairs: &[(&str, Value)]) -> Outcome {
    model.calculate(&params(pairs)).unwrap()
}

pub fn snapshot_of(tables: &BTreeMap<String, Vec<Value>>) -> Snapshot {
    let tables: HashMap<String, Table> = tables
        .iter()
        .map(|(name, rows)| {
            let rows = rows.iter().map(json_to_struct).collect();
            (name.clone(), Table { rows })
        })
        .collect();
    Snapshot { version: 1, tables }
}

pub fn json_to_struct(v: &Value) -> prost_types::Struct {
    prost_types::Struct {
        fields: v
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), json_to_value(v)))
            .collect(),
    }
}

fn json_to_value(v: &Value) -> prost_types::Value {
    use prost_types::value::Kind;
    let kind = match v {
        Value::Null => Kind::NullValue(0),
        Value::Bool(b) => Kind::BoolValue(*b),
        Value::Number(n) => Kind::NumberValue(n.as_f64().unwrap()),
        Value::String(s) => Kind::StringValue(s.clone()),
        Value::Array(a) => Kind::ListValue(prost_types::ListValue {
            values: a.iter().map(json_to_value).collect(),
        }),
        Value::Object(_) => Kind::StructValue(json_to_struct(v)),
    };
    prost_types::Value { kind: Some(kind) }
}

/// Export tables of a small template whose one part is split in three rows.
pub fn export_tables_rows() -> (Vec<Value>, Vec<Value>) {
    use export_model::{
        CellClass, ExportTemplate, Manifest, ManifestCell, ManifestSheet, ScrubRules, ValueType,
        tables::{PART_CHUNK, to_rows},
    };
    let t = ExportTemplate {
        parts: BTreeMap::from([
            ("xl/big.bin".to_owned(), vec![7u8; PART_CHUNK * 2 + 5]),
            ("xl/worksheets/sheet1.xml".to_owned(), b"<s/>".to_vec()),
        ]),
        manifest: Manifest {
            sheets: vec![ManifestSheet {
                name: "S".to_owned(),
                part_path: "xl/worksheets/sheet1.xml".to_owned(),
                deleted_rows: export_model::DeletedRows::default(),
                cells: vec![ManifestCell {
                    addr: "A1".to_owned(),
                    class: CellClass::Constant,
                    formula: None,
                    value_type: ValueType::Number,
                    has_cached_value: true,
                    blanked: false,
                }],
            }],
        },
        scrub: ScrubRules::default(),
    };
    to_rows(&t)
}
