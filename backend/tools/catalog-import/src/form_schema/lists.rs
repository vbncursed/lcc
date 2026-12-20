//! Dropdown (data validation) lists: range arithmetic and option resolving.

use std::collections::HashMap;

use crate::xlsx::{Cell, ListValidation, Workbook, XlsxError, split_a1};

use xlcalc::addr::col_to_index;

use super::{FormSchemaError, MODEL_SHEET};

/// Does `sqref` cover more than one row?
pub(super) fn spans_rows(sqref: &str) -> bool {
    let rows: Vec<(u32, u32)> = sqref
        .split_whitespace()
        .filter_map(|range| {
            let (from, to) = range.split_once(':').unwrap_or((range, range));
            Some((split_a1(from)?.2, split_a1(to)?.2))
        })
        .collect();
    rows.iter().any(|(a, b)| a != b) || rows.windows(2).any(|w| w[0] != w[1])
}

/// Does any range of `sqref` contain the cell (`col`, `row`)?
pub(super) fn covers(sqref: &str, col: &str, row: u32) -> bool {
    let Some(c) = col_to_index(col) else {
        return false;
    };
    sqref.split_whitespace().any(|range| {
        let (from, to) = range.split_once(':').unwrap_or((range, range));
        let (Some((_, c1, r1)), Some((_, c2, r2))) = (split_a1(from), split_a1(to)) else {
            return false;
        };
        (c1..=c2).contains(&c) && (r1..=r2).contains(&row)
    })
}

/// Parses `Sheet!$B$5:$B$9`, `'My Sheet'!B5:B9` or `$B$5:$B$9`.
type Corner = (u32, u32);

pub(super) fn parse_range(formula: &str) -> Option<(Option<String>, Corner, Corner)> {
    let (sheet, range) = match formula.rsplit_once('!') {
        Some((s, r)) => (Some(s.trim_matches('\'').to_owned()), r),
        None => (None, formula),
    };
    let range = range.replace('$', "");
    let (from, to) = range.split_once(':').unwrap_or((&range, &range));
    let (_, c1, r1) = split_a1(from)?;
    let (_, c2, r2) = split_a1(to)?;
    Some((sheet, (c1, r1), (c2, r2)))
}

#[derive(Default)]
pub(super) struct ListResolver {
    cache: HashMap<String, Vec<String>>,
}

impl ListResolver {
    /// The options of the list validation `v` of the cell `cell`; a list whose
    /// sheet or range cannot be found is an error.
    pub(super) fn options(
        &mut self,
        wb: &Workbook,
        v: &ListValidation,
        cell: &str,
    ) -> Result<Vec<String>, FormSchemaError> {
        if let Some(hit) = self.cache.get(&v.formula) {
            return Ok(hit.clone());
        }
        let formula = v.formula.trim();
        let resolved =
            if let Some(lit) = formula.strip_prefix('"').and_then(|f| f.strip_suffix('"')) {
                Some(lit.split(',').map(str::to_owned).collect())
            } else if let Some((sheet, from, to)) = parse_range(formula) {
                let sheet = sheet.unwrap_or_else(|| MODEL_SHEET.to_owned());
                if wb.has_sheet(&sheet) {
                    Some(read_range(wb, &sheet, from, to)?)
                } else {
                    None
                }
            } else {
                None
            };
        let Some(opts) = resolved else {
            return Err(FormSchemaError::UnresolvedList {
                cell: cell.to_owned(),
                formula: formula.to_owned(),
            });
        };
        self.cache.insert(v.formula.clone(), opts.clone());
        Ok(opts)
    }
}

/// Non-empty cell values in a rectangular range, row-major.
pub(super) fn read_range(
    wb: &Workbook,
    sheet: &str,
    (c1, r1): (u32, u32),
    (c2, r2): (u32, u32),
) -> Result<Vec<String>, XlsxError> {
    let mut out = Vec::new();
    for row in wb.sheet_rows(sheet)? {
        let row: Vec<Cell> = row?;
        let Some(first) = row.first() else { continue };
        if first.row > r2 {
            break;
        }
        if first.row < r1 {
            continue;
        }
        out.extend(
            row.into_iter()
                .filter(|c| col_to_index(&c.col).is_some_and(|n| (c1..=c2).contains(&n)))
                .map(|c| c.display_text()),
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::covers;

    #[test]
    fn covers_handles_absolute_and_malformed_refs() {
        assert!(covers("$A$1:$B$2", "B", 2));
        assert!(!covers("$A$1:$B$2", "C", 2));
        assert!(!covers("A-1:B2", "A", 1));
        assert!(!covers("AAAAAAAA1:B2", "A", 1));
        assert!(!covers("A1:B2", "$", 1));
    }
}
