//! Calculation: apply the parameters as cell overrides, read the results.

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json};
use xlcalc::{Evaluator, Overrides, SheetId, Value, addr::index_to_col};

use super::{
    CalcModel, MAIN_SHEET,
    binding::{At, Binding, Mode, SERIES_LEN, cell_value, number_param},
};
use crate::{error::CalcFailure, format::number_to_decimal_string};

/// Sheet, column and row of a cell.
pub(crate) type CellId = (SheetId, u32, u32);

/// The ten result figures of one variant, as decimal strings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Variant {
    pub capex: String,
    pub capex_smr: String,
    pub capex_mtr: String,
    pub opex: String,
    pub other_expenses: String,
    pub other_income: String,
    pub taxes: String,
    pub profit_payments: String,
    pub lcc: String,
    pub lcc_d: String,
}

impl Variant {
    pub const KEYS: usize = 10;

    /// The ten figures with their result keys, in table order.
    #[must_use]
    pub fn figures(&self) -> [(&'static str, &str); Self::KEYS] {
        [
            ("capex", &self.capex),
            ("capex_smr", &self.capex_smr),
            ("capex_mtr", &self.capex_mtr),
            ("opex", &self.opex),
            ("other_expenses", &self.other_expenses),
            ("other_income", &self.other_income),
            ("taxes", &self.taxes),
            ("profit_payments", &self.profit_payments),
            ("lcc", &self.lcc),
            ("lcc_d", &self.lcc_d),
        ]
    }

    pub(super) fn slot_mut(&mut self, key: &str) -> Option<&mut String> {
        let found = self.figures_mut().into_iter().find(|(k, _)| *k == key);
        found.map(|(_, slot)| slot)
    }

    fn figures_mut(&mut self) -> [(&'static str, &mut String); Self::KEYS] {
        [
            ("capex", &mut self.capex),
            ("capex_smr", &mut self.capex_smr),
            ("capex_mtr", &mut self.capex_mtr),
            ("opex", &mut self.opex),
            ("other_expenses", &mut self.other_expenses),
            ("other_income", &mut self.other_income),
            ("taxes", &mut self.taxes),
            ("profit_payments", &mut self.profit_payments),
            ("lcc", &mut self.lcc),
            ("lcc_d", &mut self.lcc_d),
        ]
    }
}

/// Value of a form field as the model computed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    /// Number as a decimal string, or text as is.
    One(String),
    /// A series: ten decimal strings.
    Many(Vec<String>),
}

impl FieldValue {
    /// Shorthand for [`FieldValue::One`].
    #[must_use]
    pub fn one(text: impl Into<String>) -> Self {
        Self::One(text.into())
    }
}

/// Default and effective value of one form field. A series has only
/// `effective`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldState {
    pub default: Option<String>,
    pub effective: Option<FieldValue>,
    pub hint: Option<String>,
}

/// Results of one calculation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub gpat: Variant,
    pub steel: Variant,
    pub fields: BTreeMap<String, FieldState>,
}

/// The cells one field's parameter sets, valued.
fn field_cells(id: &str, b: &Binding, param: &Json) -> Result<Vec<(At, Value)>, CalcFailure> {
    match b.mode {
        Mode::Reference => Err(invalid(id, "read-only field")),
        Mode::Input | Mode::Override => {
            let v = cell_value(param, b.numeric).map_err(|why| invalid(id, why))?;
            Ok(vec![(b.set[0], v)])
        }
        Mode::Series => {
            let items = param
                .as_array()
                .filter(|a| a.len() == SERIES_LEN)
                .ok_or_else(|| invalid(id, "expected an array of 10 numbers"))?;
            b.set
                .iter()
                .zip(items)
                .map(|(at, item)| {
                    let n = number_param(item).map_err(|why| invalid(id, why))?;
                    Ok((*at, Value::Number(n)))
                })
                .collect()
        }
    }
}

fn fixed_p88(id: &str, value: Value) -> Value {
    if id == "p88" {
        Value::Text("Без учета ДТ".to_owned())
    } else {
        value
    }
}

fn set_figure(variant: &mut Variant, key: &str, figure: String) {
    if let Some(slot) = variant.slot_mut(key) {
        *slot = figure;
    }
}

/// A cell value as form text; errors and empty cells have none.
fn value_text(v: Value) -> Option<String> {
    match v {
        Value::Number(n) if n.is_finite() => Some(number_to_decimal_string(n)),
        Value::Text(s) => Some(s),
        Value::Bool(b) => Some(if b { "TRUE" } else { "FALSE" }.to_owned()),
        _ => None,
    }
}

fn invalid(field: &str, why: impl Into<String>) -> CalcFailure {
    CalcFailure::InvalidParam {
        field: field.to_owned(),
        why: why.into(),
    }
}

fn label(at: At) -> String {
    format!("{MAIN_SHEET}!{}{}", index_to_col(at.col), at.row)
}

impl CalcModel {
    /// Calculates both variants for `params` (field id -> decimal string,
    /// text, or an array of ten for a series). No params: the workbook's own
    /// state.
    ///
    /// # Errors
    /// [`CalcFailure::InvalidParam`] for an unknown, read-only or malformed
    /// parameter; [`CalcFailure::ModelError`] if a result cell is not a
    /// finite number.
    pub fn calculate(&self, params: &Map<String, Json>) -> Result<Outcome, CalcFailure> {
        let overrides = self.overrides(params)?;
        let mut ev = self.model.evaluator(overrides);
        let mut out = Outcome::default();
        self.read_results(&mut ev, &mut out)?;
        out.fields = self.fields(&mut ev);
        for d in ev.diagnostics() {
            tracing::debug!(?d, "evaluator diagnostic");
        }
        Ok(out)
    }

    pub(crate) fn fields(&self, ev: &mut Evaluator<'_>) -> BTreeMap<String, FieldState> {
        self.bindings
            .iter()
            .map(|(id, binding)| {
                let mut state = self.field(ev, binding);
                if id == "p75" {
                    state.hint = self.p75_hint(ev);
                }
                (id.clone(), state)
            })
            .collect()
    }

    fn p75_hint(&self, ev: &mut Evaluator<'_>) -> Option<String> {
        let rules = &self.export_template()?.scrub;
        let Value::Text(raw) = ev.value(self.main, 7, 75) else {
            return None;
        };
        let clean = rules.text(&raw);
        let clean = clean.trim();
        let lower = clean.to_lowercase();
        if clean.is_empty()
            || rules
                .removed_sheets
                .iter()
                .any(|name| lower.contains(&name.to_lowercase()))
            || [
                "http:",
                "https:",
                ".local",
                "capex",
                "сарех",
                "нормативы",
                "\\\\",
            ]
            .iter()
            .any(|bad| lower.contains(bad))
        {
            None
        } else {
            Some(clean.to_owned())
        }
    }

    /// Reads both variants' figures into `out`.
    fn read_results(&self, ev: &mut Evaluator<'_>, out: &mut Outcome) -> Result<(), CalcFailure> {
        for row in &self.results {
            let pat = self.result(ev, row.pat)?;
            let steel = self.result(ev, row.steel)?;
            // Keys were validated when the model was built.
            set_figure(&mut out.gpat, &row.key, pat);
            set_figure(&mut out.steel, &row.key, steel);
        }
        Ok(())
    }

    /// The evaluator overrides a parameter set makes.
    ///
    /// # Errors
    /// As [`calculate`](Self::calculate).
    fn overrides(&self, params: &Map<String, Json>) -> Result<Overrides, CalcFailure> {
        Ok(self
            .override_cells(params)?
            .into_iter()
            .map(|(_, cell, v)| (cell, v))
            .collect())
    }

    /// The cells the parameters set (inputs, override cells, series cells)
    /// with their values; validates the parameters.
    /// The cells the params set, each with the id of the field it came from.
    pub(crate) fn override_cells<'p>(
        &self,
        params: &'p Map<String, Json>,
    ) -> Result<Vec<(&'p str, CellId, Value)>, CalcFailure> {
        let mut cells = Vec::new();
        for (id, param) in params {
            let b = self
                .bindings
                .get(id)
                .ok_or_else(|| invalid(id, "unknown field"))?;
            for (at, v) in field_cells(id, b, param)? {
                cells.push((id.as_str(), (self.main, at.col, at.row), fixed_p88(id, v)));
            }
        }
        if !params.contains_key("p88")
            && let Some(binding) = self.bindings.get("p88")
        {
            let fixed = Json::String("Без учета ДТ".to_owned());
            for (at, value) in field_cells("p88", binding, &fixed)? {
                cells.push(("p88", (self.main, at.col, at.row), value));
            }
        }
        Ok(cells)
    }

    fn result(&self, ev: &mut Evaluator<'_>, at: At) -> Result<String, CalcFailure> {
        let error = match ev.value(self.main, at.col, at.row) {
            Value::Number(n) if n.is_finite() => return Ok(number_to_decimal_string(n)),
            Value::Number(_) => "non-finite number".to_owned(),
            Value::Error(e) => e.as_str().to_owned(),
            other => format!("not a number: {other:?}"),
        };
        Err(CalcFailure::ModelError {
            cell: label(at),
            error,
            detail: format!("evaluator diagnostics: {:?}", ev.diagnostics()),
        })
    }

    fn text(&self, ev: &mut Evaluator<'_>, at: At) -> Option<String> {
        let v = ev.value(self.main, at.col, at.row);
        if let Value::Error(e) = &v {
            tracing::debug!(cell = %label(at), error = e.as_str(), "field cell holds an error");
        }
        value_text(v)
    }

    fn field(&self, ev: &mut Evaluator<'_>, b: &Binding) -> FieldState {
        let default = b.default.and_then(|at| self.text(ev, at));
        let effective = if b.mode == Mode::Series {
            b.effective
                .iter()
                .map(|at| self.text(ev, *at))
                .collect::<Option<Vec<_>>>()
                .map(FieldValue::Many)
        } else {
            self.text(ev, b.effective[0]).map(FieldValue::One)
        };
        FieldState {
            default,
            effective,
            hint: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use xlcalc::ExcelError;

    use super::*;

    #[test]
    fn value_text_renders_numbers_text_and_bools_only() {
        assert_eq!(value_text(Value::Number(2.5)).as_deref(), Some("2.5"));
        assert_eq!(value_text(Value::Text("a".into())).as_deref(), Some("a"));
        assert_eq!(value_text(Value::Bool(true)).as_deref(), Some("TRUE"));
        assert_eq!(value_text(Value::Bool(false)).as_deref(), Some("FALSE"));
        assert_eq!(value_text(Value::Number(f64::INFINITY)), None);
        assert_eq!(value_text(Value::Empty), None);
        assert_eq!(value_text(Value::Error(ExcelError::Na)), None);
    }
}
