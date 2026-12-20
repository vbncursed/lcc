//! Service tables read only by `calc`: `__binding` (form field -> cells of
//! «2. Модель») and `__results` (result key -> cells of the two variants).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::form_schema::{Binding, Mode};

pub const BINDING_TABLE: &str = "__binding";
pub const RESULTS_TABLE: &str = "__results";

/// Result keys with their cells in «2. Модель» (block `H5:N12`): `H`.. is
/// the ГПАТ variant, `K`.. the steel one. Only the capex row has the СМР
/// (`I`/`L`) and МТР (`J`/`M`) split.
const RESULTS: [(&str, &str, &str); 10] = [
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

fn addr(cells: &[String], series: bool) -> Value {
    if series {
        json!(cells)
    } else {
        json!(cells.first())
    }
}

fn binding_row(b: &Binding) -> Value {
    let series = b.mode == Mode::Series;
    let mut row = json!({ "id": b.id, "mode": b.mode.as_str() });
    if let Some(m) = row.as_object_mut() {
        if let Some(ty) = b.ty {
            m.insert("type".to_owned(), json!(ty));
        }
        if !b.set.is_empty() {
            m.insert("set".to_owned(), addr(&b.set, series));
        }
        if let Some(d) = &b.default {
            m.insert("default".to_owned(), json!(d));
        }
        m.insert("effective".to_owned(), addr(&b.effective, series));
    }
    row
}

/// The `__binding` and `__results` tables.
#[must_use]
pub fn tables(bindings: &[Binding]) -> BTreeMap<String, Vec<Value>> {
    let results = RESULTS
        .iter()
        .map(|(key, pat, steel)| json!({ "key": key, "pat": pat, "steel": steel }))
        .collect();
    BTreeMap::from([
        (
            BINDING_TABLE.to_owned(),
            bindings.iter().map(binding_row).collect(),
        ),
        (RESULTS_TABLE.to_owned(), results),
    ])
}
