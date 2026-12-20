//! Dependent dropdowns: `INDIRECT($X$22)` whose helper cell is
//! `VLOOKUP(<parent cell>, <table>, <n>, 0)` returning a defined-name per
//! parent value. Resolved into `options_by`.

use serde_json::{Map, Value, json};
use xlcalc::addr::col_to_index;

use crate::xlsx::{Cell, Workbook, split_a1};

use super::lists::{parse_range, read_range};
use super::{FormSchemaError, MODEL_SHEET};

/// A select field whose options come from `INDIRECT(...)`.
pub(super) struct Pending {
    /// Index into the field list.
    pub(super) field: usize,
    /// The validated cell, e.g. `C25`.
    pub(super) cell: String,
    /// The validation formula.
    pub(super) formula: String,
    /// The validation's `sqref` spans more than one row.
    pub(super) multi_row: bool,
}

pub(super) fn is_indirect(formula: &str) -> bool {
    let f = formula.trim();
    f.get(..9)
        .is_some_and(|p| p.eq_ignore_ascii_case("INDIRECT("))
}

/// A parsed `VLOOKUP(parent, sheet!range, n, 0)` helper formula.
struct Lookup {
    helper: String,
    helper_formula: String,
    parent: String,
    sheet: String,
    first_col: u32,
    rows: (u32, u32),
    column: u32,
}

impl Lookup {
    fn err(&self, reason: impl Into<String>) -> FormSchemaError {
        FormSchemaError::UnresolvedIndirect {
            cell: self.helper.clone(),
            formula: self.helper_formula.clone(),
            reason: reason.into(),
        }
    }
}

/// `(column, row, row_is_absolute)` of a single cell reference like `$X$22`.
fn parse_cell(s: &str) -> Option<(String, u32, bool)> {
    let s = s.trim();
    let i = s.find(|c: char| c.is_ascii_digit())?;
    let row_abs = s[..i].ends_with('$');
    let plain = s.replace('$', "");
    let (col, _, row) = split_a1(&plain)?;
    Some((col.to_ascii_uppercase(), row, row_abs))
}

/// `inner` split at the commas outside a quoted sheet name, trimmed.
fn split_args(inner: &str) -> Vec<&str> {
    let (mut args, mut start, mut quoted) = (Vec::new(), 0, false);
    for (i, c) in inner.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            ',' if !quoted => {
                args.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    args.push(inner[start..].trim());
    args
}

/// The cell, range and column index of an exact-match `VLOOKUP(..)` call.
fn vlookup_args(formula: &str) -> Result<(&str, &str, &str), String> {
    let f = formula.trim();
    let inner = f
        .get(..8)
        .filter(|p| p.eq_ignore_ascii_case("VLOOKUP("))
        .and_then(|_| f[8..].strip_suffix(')'))
        .ok_or("helper formula is not VLOOKUP(cell, range, n, 0)")?;
    let args = split_args(inner);
    let [cell, range, n, exact] = args[..] else {
        return Err("VLOOKUP needs exactly 4 arguments (cell, range, n, 0)".to_owned());
    };
    if !(exact == "0" || exact.eq_ignore_ascii_case("FALSE")) {
        return Err(format!(
            "VLOOKUP must be an exact match (0/FALSE), got `{exact}`"
        ));
    }
    Ok((cell, range, n))
}

/// Strict `VLOOKUP(<cell>,<range>,<n>,0|FALSE)`; a range without a sheet is
/// on the model sheet. The key column is the left edge of the range.
///
/// # Errors
/// A precise reason why the formula is not supported.
fn parse_vlookup(helper: &str, formula: &str) -> Result<Lookup, String> {
    let (cell, range, n) = vlookup_args(formula)?;
    let (col, row, _) = parse_cell(cell).ok_or("first VLOOKUP argument is not a single cell")?;
    if !matches!(col.as_str(), "C" | "D" | "E") {
        return Err(format!(
            "first VLOOKUP argument `{cell}` is not a value cell (C, D or E) of a field"
        ));
    }
    let (sheet, (c1, r1), (c2, r2)) =
        parse_range(range).ok_or("second VLOOKUP argument is not a range")?;
    let width = c2.saturating_sub(c1) + 1;
    let column: u32 = n
        .parse()
        .map_err(|_| format!("column index `{n}` is not a number"))?;
    if !(1..=width).contains(&column) {
        return Err(format!(
            "column index {column} is outside the {width}-column table"
        ));
    }
    Ok(Lookup {
        helper: helper.to_owned(),
        helper_formula: formula.to_owned(),
        parent: format!("p{row}"),
        sheet: sheet.unwrap_or_else(|| MODEL_SHEET.to_owned()),
        first_col: c1,
        rows: (r1, r2),
        column,
    })
}

/// All values a field can take, once known.
///
/// Note: JSON object keys are sorted on output (no `preserve_order`) while list
/// values keep sheet order, so for a chained `options_by` parent the union
/// follows the sorted keys, not the order of first appearance in the sheet.
fn parent_values(field: &Value) -> Option<Vec<String>> {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array().map_or_default(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
    };
    let options = strings(&field["options"]);
    if !options.is_empty() {
        return Some(options);
    }
    let map = field["options_by"]["map"].as_object()?;
    let mut out: Vec<String> = Vec::new();
    for v in map.values().flat_map(strings) {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    Some(out).filter(|o| !o.is_empty())
}

/// `(key, name)` per row of the lookup table, document order.
fn table(wb: &Workbook, l: &Lookup) -> Result<Vec<(String, Option<String>)>, FormSchemaError> {
    if !wb.has_sheet(&l.sheet) {
        return Err(l.err(format!("lookup sheet `{}` does not exist", l.sheet)));
    }
    let want = l.first_col + l.column - 1;
    let mut out = Vec::new();
    for row in wb.sheet_rows(&l.sheet)? {
        let row: Vec<Cell> = row?;
        let Some(first) = row.first() else { continue };
        if first.row > l.rows.1 {
            break;
        }
        if first.row < l.rows.0 {
            continue;
        }
        let at = |c: u32| row.iter().find(|x| col_to_index(&x.col) == Some(c));
        if let Some(key) = at(l.first_col) {
            let name = at(want).map(|n| n.value.clone()).filter(|n| !n.is_empty());
            out.push((key.value.clone(), name));
        }
    }
    Ok(out)
}

/// For each parent value, the options of the child chosen through the lookup table.
fn options_map(
    wb: &Workbook,
    lookup: &Lookup,
    values: Vec<String>,
) -> Result<Map<String, Value>, FormSchemaError> {
    let rows = table(wb, lookup)?;
    let mut map = Map::new();
    for value in values {
        let Some((_, name)) = rows.iter().find(|(k, _)| *k == value) else {
            return Err(lookup.err(format!(
                "value `{value}` of `{}` not found in the lookup table",
                lookup.parent
            )));
        };
        let Some(name) = name else {
            return Err(lookup.err(format!("lookup row of `{value}` has no name")));
        };
        map.insert(value, json!(expand_name(wb, lookup, name)?));
    }
    Ok(map)
}

fn expand_name(wb: &Workbook, l: &Lookup, name: &str) -> Result<Vec<String>, FormSchemaError> {
    let Some(reference) = wb.defined_names().get(name) else {
        return Err(l.err(format!("name `{name}` is not a valid defined name")));
    };
    let Some((Some(sheet), from, to)) = parse_range(reference) else {
        return Err(l.err(format!(
            "name `{name}` has unsupported reference `{reference}`"
        )));
    };
    if !wb.has_sheet(&sheet) {
        return Err(l.err(format!("name `{name}` points to missing sheet `{sheet}`")));
    }
    let values: Vec<String> = read_range(wb, &sheet, from, to)?
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect();
    if values.is_empty() {
        return Err(l.err(format!("name `{name}` ({reference}) has no values")));
    }
    Ok(values)
}

fn find_helper<'a>(area: &'a [Vec<Cell>], col: &str, row: u32) -> Option<&'a Cell> {
    area.iter()
        .flatten()
        .find(|c| c.row == row && c.col.eq_ignore_ascii_case(col))
}

/// The `VLOOKUP` helper behind one pending `INDIRECT` dropdown.
fn pending_lookup(area: &[Vec<Cell>], p: &Pending) -> Result<Lookup, FormSchemaError> {
    let unresolved =
        |cell: &str, formula: &str, reason: &str| FormSchemaError::UnresolvedIndirect {
            cell: cell.to_owned(),
            formula: formula.to_owned(),
            reason: reason.to_owned(),
        };
    let inner = p.formula.trim()[9..].strip_suffix(')').unwrap_or("");
    let Some((hcol, hrow, row_abs)) = parse_cell(inner) else {
        return Err(unresolved(
            &p.cell,
            &p.formula,
            "INDIRECT argument is not a single cell",
        ));
    };
    let helper = format!("{hcol}{hrow}");
    if p.multi_row && !row_abs {
        return Err(unresolved(
            &p.cell,
            &p.formula,
            "relative INDIRECT reference over a multi-row range shifts per row; use an \
            absolute row",
        ));
    }
    let hformula = find_helper(area, &hcol, hrow).and_then(|c| c.formula.as_deref());
    let Some(hformula) = hformula else {
        return Err(unresolved(
            &helper,
            &p.formula,
            "helper cell has no formula",
        ));
    };
    parse_vlookup(&helper, hformula).map_err(|reason| unresolved(&helper, hformula, &reason))
}

/// Resolves every pending field into `options_by`, parents before children.
pub(super) fn resolve(
    wb: &Workbook,
    area: &[Vec<Cell>],
    fields: &mut [Value],
    pending: Vec<Pending>,
) -> Result<(), FormSchemaError> {
    let mut todo = Vec::new();
    for p in pending {
        let lookup = pending_lookup(area, &p)?;
        todo.push((p, lookup));
    }

    while !todo.is_empty() {
        let before = todo.len();
        let mut deferred = Vec::new();
        for (p, lookup) in todo {
            let parent = fields
                .iter()
                .position(|f| f["id"] == lookup.parent.as_str());
            let Some(parent) = parent else {
                return Err(lookup.err(format!("parent field `{}` does not exist", lookup.parent)));
            };
            let Some(values) = parent_values(&fields[parent]) else {
                deferred.push((p, lookup));
                continue;
            };
            let map = options_map(wb, &lookup, values)?;
            fields[p.field]["options_by"] = json!({"depends_on": lookup.parent, "map": map});
        }
        if deferred.len() == before {
            let (_, l) = &deferred[0];
            return Err(l.err(format!("parent `{}` has no known options", l.parent)));
        }
        todo = deferred;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // why: test code

    use super::{parse_vlookup, split_args};

    #[test]
    fn arguments_split_outside_quoted_sheet_names_only() {
        assert_eq!(
            split_args("C20, 'A,B'!$A$1:$C$5 ,2,0"),
            ["C20", "'A,B'!$A$1:$C$5", "2", "0"]
        );
    }

    #[test]
    fn vlookup_on_a_sheet_with_a_comma_in_its_name_parses() {
        let l = parse_vlookup("X22", "VLOOKUP(C20,'A,B'!$A$1:$C$5,2,0)").unwrap();
        assert_eq!((l.sheet.as_str(), l.column, l.rows), ("A,B", 2, (1, 5)));
    }
}
