//! Series fields: a caption row (`1 год` …) followed by a row of ten shares.

use crate::xlsx::{Cell, Workbook};

use super::FormSchemaError;
use super::classify::Legend;

pub(super) const SHARE_COLS: [&str; 10] = ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"];

/// A caption row whose `C` is `1 год` and which is followed by a shares row.
pub(super) fn is_series_caption(caption: &[Cell], next: Option<&[Cell]>) -> bool {
    let c = caption.iter().find(|c| c.col == "C");
    c.is_some_and(|c| c.value == "1 год")
        && next.is_some_and(|n| n.iter().any(|c| c.col == "C" && !c.value.is_empty()))
}

/// Raw values of the ten share cells (empty string when absent). Every present
/// share cell must be filled with one of the legend colours.
pub(super) fn shares(
    wb: &Workbook,
    legend: &Legend,
    shares_row: &[Cell],
    row_no: u32,
) -> Result<Vec<String>, FormSchemaError> {
    SHARE_COLS
        .iter()
        .map(|col| {
            // Deliberate tolerance: empty, unstyled share cells occur in the real
            // sheet and are read as "". A styled share cell must still carry a
            // legend fill (a foreign fill is an `UnknownFill` error below).
            let Some(cell) = shares_row.iter().find(|c| c.col == *col) else {
                return Ok(String::new());
            };
            legend.classify(wb, Some(cell), &format!("{col}{row_no}"))?;
            Ok(cell.value.clone())
        })
        .collect()
}
