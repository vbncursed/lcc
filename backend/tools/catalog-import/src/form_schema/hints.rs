//! Public, input-dependent hints from the model sheet.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use xlcalc::{Expr, Func, parse};

use crate::xlsx::{Cell, Workbook};

use super::{FormSchemaError, cell, get};

const NORMS: &str = "Нормативы";

pub(super) fn literal(row: &[Cell]) -> &str {
    let Some(cell) = get(row, "G") else { return "" };
    if cell.row == 56 || cell.formula.is_some() || !safe(&cell.value) {
        ""
    } else {
        cell.value.trim()
    }
}

fn safe(value: &str) -> bool {
    let lower = value.to_lowercase();
    !lower.contains("http:") && !lower.contains("https:") && !lower.contains(".local")
}

fn args(area: &[Vec<Cell>], row: u32, func: Func) -> Option<Vec<Expr>> {
    let formula = cell(area, row, "G")?.formula.as_deref()?;
    let formula = if row == 32 {
        formula.replace("Сероводород", "C32")
    } else {
        formula.to_owned()
    };
    let Expr::Call(f, ref args) = parse(&formula).ok()? else {
        return None;
    };
    (f == func).then(|| args.clone())
}

fn text(expr: &Expr) -> Option<&str> {
    let Expr::Text(value) = expr else { return None };
    safe(value).then_some(value.as_str())
}

fn same(expr: Option<&Expr>, formula: &str) -> bool {
    expr.zip(parse(formula).ok().as_ref())
        .is_some_and(|(a, b)| a == b)
}

fn field_options(fields: &[Value], id: &str) -> Vec<String> {
    fields
        .iter()
        .find(|f| f["id"] == id)
        .and_then(|f| f["options"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

fn set(fields: &mut [Value], id: &str, parent: &str, map: &BTreeMap<String, String>) {
    if let Some(field) = fields.iter_mut().find(|f| f["id"] == id) {
        field["hint"] = json!("");
        field["hint_by"] = json!({ "depends_on": parent, "map": map });
    }
}

fn norms(wb: &Workbook) -> Result<Vec<Vec<Cell>>, FormSchemaError> {
    if !wb.has_sheet(NORMS) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for row in wb.sheet_rows(NORMS)? {
        let row = row?;
        if row.first().is_some_and(|c| (30..=34).contains(&c.row)) {
            out.push(row);
        }
    }
    Ok(out)
}

fn reference_formula(area: &[Vec<Cell>], row: u32, index: u8) -> bool {
    let Some(formula) = cell(area, row, "C").and_then(|c| c.formula.as_deref()) else {
        return false;
    };
    let formula = formula.replace("'2. Модель'!", "");
    let expected = format!("VLOOKUP($C$22,Нормативы!$B$30:$D$34,{index},0)");
    parse(&formula).ok() == parse(&expected).ok()
}

fn reference_values(area: &[Vec<Cell>], rows: &[Vec<Cell>], fields: &mut [Value], row: u32) {
    let (id, col, index) = match row {
        23 => ("p23", "C", 2),
        24 => ("p24", "D", 3),
        _ => return,
    };
    if !reference_formula(area, row, index) {
        return;
    }
    let mut map = BTreeMap::new();
    for option in field_options(fields, "p22") {
        let Some(value) = rows
            .iter()
            .find(|r| get(r, "B").is_some_and(|c| c.value == option))
            .and_then(|r| get(r, col))
            .filter(|c| c.formula.is_none() && safe(&c.value))
        else {
            continue;
        };
        map.insert(option, value.value.clone());
    }
    if let Some(field) = fields
        .iter_mut()
        .find(|f| f["id"] == id && f["mode"] == "reference")
    {
        field["value_by"] = json!({ "depends_on": "p22", "map": map });
    }
}

fn medium_prefix(area: &[Vec<Cell>]) -> Option<String> {
    let g22 = args(area, 22, Func::Concatenate)?;
    let prefix = g22.first().and_then(text)?;
    if g22.len() != 2 || !same(g22.get(1), "VLOOKUP(C22,Нормативы!$B$30:$G$34,4,0)") {
        return None;
    }
    Some(prefix.to_owned())
}

fn temperature_note(area: &[Vec<Cell>]) -> Option<String> {
    let g24 = args(area, 24, Func::If)?;
    let note = g24.get(1).and_then(text)?;
    if g24.len() != 3 || !same(g24.first(), r#"RIGHT(C24,1)="*""#) || text(&g24[2]) != Some("") {
        return None;
    }
    let c24 = cell(area, 24, "C").and_then(|c| c.formula.as_deref())?;
    let c24 = c24.replace("'2. Модель'!", "");
    if parse(&c24).ok() != parse("VLOOKUP($C$22,Нормативы!$B$30:$D$34,3,0)").ok() {
        return None;
    }
    Some(note.to_owned())
}

fn medium_hints(rows: &[Vec<Cell>], area: &[Vec<Cell>], fields: &mut [Value]) {
    let (Some(prefix), Some(note)) = (medium_prefix(area), temperature_note(area)) else {
        return;
    };
    let mut descriptions = BTreeMap::new();
    let mut temperatures = BTreeMap::new();
    for option in field_options(fields, "p22") {
        let Some(row) = rows
            .iter()
            .find(|row| get(row, "B").is_some_and(|c| c.value == option))
        else {
            continue;
        };
        if let Some(value) = get(row, "E")
            .filter(|c| c.formula.is_none())
            .map(|c| c.value.as_str())
            .filter(|s| safe(s))
        {
            descriptions.insert(option.clone(), format!("{prefix}{value}"));
        }
        if let Some(value) = get(row, "D").filter(|c| c.formula.is_none()) {
            temperatures.insert(
                option,
                if value.value.ends_with('*') {
                    note.clone()
                } else {
                    String::new()
                },
            );
        }
    }
    set(fields, "p22", "p22", &descriptions);
    set(fields, "p24", "p22", &temperatures);
}

fn choice_values<'a>(
    area: &'a [Vec<Cell>],
    row: u32,
    args: &'a [Expr],
) -> Option<(&'a str, &'a str)> {
    let (yes, no) = if row == 30 {
        (args.get(1).and_then(text), args.get(2).and_then(text))
    } else if same(args.get(1), "X32") && same(args.get(2), "Y32") {
        (
            cell(area, 32, "X")
                .filter(|c| c.formula.is_none())
                .map(|c| c.value.as_str()),
            cell(area, 32, "Y")
                .filter(|c| c.formula.is_none())
                .map(|c| c.value.as_str()),
        )
    } else {
        return None;
    };
    Some((yes.filter(|s| safe(s))?, no.filter(|s| safe(s))?))
}

fn choice_hints(area: &[Vec<Cell>], fields: &mut [Value], row: u32) {
    let Some(args) = args(area, row, Func::If) else {
        return;
    };
    let Some(Expr::Binary(xlcalc::BinOp::Eq, _, condition)) = args.first() else {
        return;
    };
    let Some(choice) = text(condition) else {
        return;
    };
    let expected = if row == 30 {
        r#"C30="зимний""#
    } else {
        r#"C32="до 1%""#
    };
    if args.len() != 3 || !same(args.first(), expected) {
        return;
    }
    let Some((yes, no)) = choice_values(area, row, &args) else {
        return;
    };
    let id = format!("p{row}");
    let map = field_options(fields, &id)
        .into_iter()
        .map(|value| {
            let hint = if value == choice { yes } else { no };
            (value, hint.to_owned())
        })
        .collect();
    set(fields, &id, &id, &map);
}

fn p75_literal_hint(wb: &Workbook, area: &[Vec<Cell>], fields: &mut [Value]) {
    let rules = export_model::ScrubRules::new(wb.sheet_names().map(str::to_owned).collect());
    let Some(hint) = cell(area, 75, "G")
        .and_then(|cell| cell.formula.as_deref())
        .and_then(|formula| export_model::p75_hint::literal(formula, &rules))
    else {
        return;
    };
    if let Some(field) = fields.iter_mut().find(|f| f["id"] == "p75") {
        field["hint"] = json!(hint);
        field["hint_static"] = json!(true);
    }
}

pub(super) fn resolve(
    wb: &Workbook,
    area: &[Vec<Cell>],
    fields: &mut [Value],
) -> Result<(), FormSchemaError> {
    let rows = norms(wb)?;
    reference_values(area, &rows, fields, 23);
    reference_values(area, &rows, fields, 24);
    medium_hints(&rows, area, fields);
    choice_hints(area, fields, 30);
    choice_hints(area, fields, 32);
    p75_literal_hint(wb, area, fields);
    Ok(())
}
