//! `__binding` / `__results` rows and the parsing of parameter values.

use serde_json::Value as Json;
use xlcalc::{Value, addr::parse_a1};

use crate::error::CalcError;

/// A cell on the main sheet.
#[derive(Debug, Clone, Copy)]
pub(super) struct At {
    pub col: u32,
    pub row: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Input,
    Override,
    Reference,
    Series,
}

pub(super) const SERIES_LEN: usize = 10;

#[derive(Debug)]
pub(super) struct Binding {
    pub mode: Mode,
    pub numeric: bool,
    pub set: Vec<At>,
    pub default: Option<At>,
    pub effective: Vec<At>,
}

#[derive(Debug)]
pub(super) struct ResultRow {
    pub key: String,
    pub pat: At,
    pub steel: At,
}

fn gap(what: &str) -> CalcError {
    CalcError::CatalogGap(format!("model tables missing: {what}"))
}

fn at(v: &Json) -> Option<At> {
    let (col, row) = parse_a1(v.as_str()?)?;
    Some(At { col, row })
}

/// One address or an array of addresses.
fn ats(v: Option<&Json>) -> Option<Vec<At>> {
    match v? {
        Json::Array(items) => items.iter().map(at).collect(),
        one => at(one).map(|a| vec![a]),
    }
}

fn mode_of(name: Option<&str>) -> Option<Mode> {
    Some(match name? {
        "input" => Mode::Input,
        "override" => Mode::Override,
        "reference" => Mode::Reference,
        "series" => Mode::Series,
        _ => return None,
    })
}

/// How many cells a mode sets and reads, and whether it needs a default.
fn shape_ok(mode: Mode, set: &[At], effective: &[At], has_default: bool) -> bool {
    match mode {
        Mode::Input => set.len() == 1 && effective.len() == 1,
        Mode::Override => set.len() == 1 && effective.len() == 1 && has_default,
        Mode::Reference => effective.len() == 1,
        Mode::Series => set.len() == SERIES_LEN && effective.len() == SERIES_LEN,
    }
}

pub(super) fn parse_binding(row: &Json) -> Result<(String, Binding), CalcError> {
    let id = row.get("id").and_then(Json::as_str).unwrap_or_default();
    let bad = || gap(&format!("malformed {} row {id:?}", super::BINDING_TABLE));
    let mode = mode_of(row.get("mode").and_then(Json::as_str)).ok_or_else(bad)?;
    let set = if mode == Mode::Reference {
        Vec::new()
    } else {
        ats(row.get("set")).ok_or_else(bad)?
    };
    let effective = ats(row.get("effective")).ok_or_else(bad)?;
    let default = row.get("default").map(at);
    if id.is_empty()
        || !shape_ok(mode, &set, &effective, matches!(default, Some(Some(_))))
        || matches!(default, Some(None))
    {
        return Err(bad());
    }
    let numeric = row.get("type").and_then(Json::as_str) == Some("number");
    Ok((
        id.to_owned(),
        Binding {
            mode,
            numeric,
            set,
            default: default.flatten(),
            effective,
        },
    ))
}

pub(super) fn parse_result(row: &Json) -> Result<ResultRow, CalcError> {
    let bad = || gap(&format!("malformed {} row", super::RESULTS_TABLE));
    Ok(ResultRow {
        key: row
            .get("key")
            .and_then(Json::as_str)
            .ok_or_else(bad)?
            .to_owned(),
        pat: row.get("pat").and_then(at).ok_or_else(bad)?,
        steel: row.get("steel").and_then(at).ok_or_else(bad)?,
    })
}

/// A plain decimal (`-12`, `0.035`, `.5`): no exponent, no spaces, finite.
pub(super) fn parse_decimal(s: &str) -> Option<f64> {
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (int, frac) = match body.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (body, None),
    };
    let digits = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
    let ok = digits(int)
        && frac.is_none_or(|f| !f.is_empty() && digits(f))
        && (!int.is_empty() || frac.is_some());
    if !ok {
        return None;
    }
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Parameter value -> cell value for a settable cell.
pub(super) fn cell_value(param: &Json, numeric: bool) -> Result<Value, String> {
    if numeric {
        return number_param(param).map(Value::Number);
    }
    match param {
        Json::String(s) => Ok(Value::Text(s.clone())),
        Json::Number(n) => Ok(Value::Text(n.to_string())),
        Json::Bool(b) => Ok(Value::Text(b.to_string())),
        _ => Err("expected a string".to_owned()),
    }
}

pub(super) fn number_param(param: &Json) -> Result<f64, String> {
    match param {
        Json::String(s) => parse_decimal(s).ok_or_else(|| "expected a decimal number".to_owned()),
        Json::Number(n) => n
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| "expected a finite number".to_owned()),
        _ => Err("expected a decimal number".to_owned()),
    }
}
