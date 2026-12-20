//! Public descriptions of price indices selected by the regional lookup.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use xlcalc::parse;

use crate::xlsx::{Cell, Workbook};

use super::{FormSchemaError, cell};

const SHEET: &str = "Ценовые предпосылки";
const COLS: [&str; 12] = ["F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q"];

fn formula(rows: &[Vec<Cell>], row: u32, col: &str, expected: &str) -> bool {
    let actual = cell(rows, row, col)
        .and_then(|c| c.formula.as_deref())
        .and_then(|s| parse(s).ok());
    actual
        .zip(parse(expected).ok())
        .is_some_and(|(a, b)| a == b)
}

fn lookup(rows: &[Vec<Cell>], row: u32, position: &str) -> bool {
    let expression = format!("HLOOKUP($E$7,$F$7:$Q$33,B{row},0)");
    formula(rows, row, "E", &expression)
        && cell(rows, row, "B").is_some_and(|c| c.formula.is_none() && c.value == position)
}

fn index_formula(area: &[Vec<Cell>], rows: &[Vec<Cell>], row: u32) -> bool {
    let Some((hint, value, index, position)) = index_definition(row) else {
        return false;
    };
    formula(area, row, "G", hint)
        && formula(area, row, "C", value)
        && formula(rows, if row == 83 { 13 } else { 11 }, "D", "$E$8")
        && lookup(rows, index, position)
        && (row != 83 || lookup(rows, 14, "8"))
}

fn index_definition(row: u32) -> Option<(&'static str, &'static str, u32, &'static str)> {
    match row {
        81 => Some((
            "'Ценовые предпосылки'!$D$11",
            "'Ценовые предпосылки'!$E$11",
            11,
            "5",
        )),
        82 => Some((
            "'Ценовые предпосылки'!$D$11",
            "'Ценовые предпосылки'!$E$12",
            12,
            "6",
        )),
        83 => Some((
            "'Ценовые предпосылки'!$D$13",
            "IF('Ценовые предпосылки'!$E$14>0,'Ценовые предпосылки'!$E$14,'Ценовые предпосылки'!$E$13)",
            13,
            "7",
        )),
        _ => None,
    }
}

fn source_map(wb: &Workbook, rows: &[Vec<Cell>], fields: &[Value]) -> BTreeMap<String, String> {
    let options: BTreeSet<_> = fields
        .iter()
        .find(|f| f["id"] == "p16")
        .and_then(|f| f["options"].as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let rules = export_model::ScrubRules::new(wb.sheet_names().map(str::to_lowercase).collect());
    let mut out = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for col in COLS {
        let Some(region) = allowed_region(rows, col, &options) else {
            continue;
        };
        if !seen.insert(region.to_owned()) {
            duplicates.insert(region.to_owned());
        }
        let Some(source_cell) = cell(rows, 8, col) else {
            continue;
        };
        let source = source_cell.value.trim();
        if source.is_empty()
            || source_has_unsafe_content(source, &rules)
            || source_cell.formula.is_some()
        {
            continue;
        }
        out.insert(region.to_owned(), source.to_owned());
    }
    for duplicate in duplicates {
        out.remove(&duplicate);
    }
    out
}

fn allowed_region<'a>(
    rows: &'a [Vec<Cell>],
    col: &str,
    options: &BTreeSet<&str>,
) -> Option<&'a str> {
    let region = cell(rows, 7, col)?;
    let value = region.value.trim();
    (!value.is_empty() && options.contains(value) && region.formula.is_none()).then_some(value)
}

fn source_has_unsafe_content(source: &str, rules: &export_model::ScrubRules) -> bool {
    let lower = source.to_lowercase();
    unsafe_address(source)
        || source.contains('!')
        || source_mentions_sheet(&lower, rules)
        || export_model::ScrubRules::default().text(source) != source
}

fn unsafe_address(source: &str) -> bool {
    if source.contains(":/") || source.contains(":\\") {
        return true;
    }
    source
        .split(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';' | '='
                )
        })
        .filter(|token| !token.is_empty())
        .any(address_token)
}

fn address_token(token: &str) -> bool {
    let path = token.len() > 1 && (token.starts_with('/') || token.starts_with('\\'));
    path || token.starts_with("~/")
        || token.starts_with("../")
        || token.starts_with("./")
        || relative_path(token)
        || token.contains('@')
        || uri_scheme(token)
        || network_host(token)
}

fn relative_path(token: &str) -> bool {
    if token.contains('\\') {
        return true;
    }
    if !token.contains('/') || token == "/" {
        return false;
    }
    let token = token.trim_end_matches('.');
    if token
        .split('/')
        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let Some((prefix, number)) = token.rsplit_once('/') else {
        return false;
    };
    let prefix = prefix
        .strip_suffix("ИФ")
        .or_else(|| prefix.strip_suffix("иф"));
    !(prefix.is_some_and(|p| p.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit()))
}

fn uri_scheme(token: &str) -> bool {
    let Some((scheme, rest)) = token.split_once(':') else {
        return false;
    };
    !rest.is_empty()
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn network_host(token: &str) -> bool {
    let host = token
        .split('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches('.');
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    let Some((prefix, suffix)) = host.rsplit_once('.') else {
        return false;
    };
    !prefix.is_empty()
        && (2..=63).contains(&suffix.len())
        && prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        && suffix.bytes().all(|b| b.is_ascii_alphabetic())
}

fn source_mentions_sheet(source: &str, rules: &export_model::ScrubRules) -> bool {
    if source != "данные газпром нефти" {
        return rules.mentions_sheet(source);
    }
    let mut restricted = rules.clone();
    restricted.removed_sheets.retain(|name| name != "данные");
    restricted.mentions_sheet(source)
}

pub(super) fn resolve(
    wb: &Workbook,
    area: &[Vec<Cell>],
    fields: &mut [Value],
) -> Result<(), FormSchemaError> {
    if !wb.has_sheet(SHEET) {
        return Ok(());
    }
    let mut rows = Vec::new();
    for row in wb.sheet_rows(SHEET)? {
        let row = row?;
        if row.first().is_some_and(|c| (7..=14).contains(&c.row)) {
            rows.push(row);
        }
    }
    if !formula(&rows, 7, "E", "'2. Модель'!$C$16") || !lookup(&rows, 8, "2") {
        return Ok(());
    }
    let map = source_map(wb, &rows, fields);
    for row in [81, 82, 83] {
        if index_formula(area, &rows, row)
            && let Some(field) = fields.iter_mut().find(|f| f["id"] == format!("p{row}"))
        {
            field["hint"] = json!("");
            field["hint_by"] = json!({"depends_on": "p16", "map": map});
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::source_has_unsafe_content;

    #[test]
    fn public_source_exception_does_not_hide_another_sheet_name() {
        let rules = export_model::ScrubRules::new(vec!["данные".into(), "данные газпром".into()]);
        assert!(source_has_unsafe_content("Данные Газпром нефти", &rules));
    }
}
