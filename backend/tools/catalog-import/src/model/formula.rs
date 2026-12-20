//! The formula cells of the model: shared formulas unshared, names and
//! external references resolved, the result parsed.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{ModelError, Names, Site, parse_error, value};
use crate::report::{ExternalRef, Report, is_external};
use crate::shared_formulas::{Masters, SharedError};
use crate::xlsx::{CellKind, Workbook};

use super::external;

pub(super) fn formula_cell(
    at: &Site<'_>,
    masters: &mut Masters,
    ctx: (&Workbook, &Names, &HashSet<String>),
    report: &mut Report,
) -> Result<Value, ModelError> {
    let c = at.cell;
    let Some((text, d_col, d_row)) = shared_source(at, masters)? else {
        return Ok(Value::Null); // unreachable: callers pass formula cells only
    };
    let cached = if c.value.is_empty() && c.kind == CellKind::Number {
        Value::Null
    } else {
        value(at, c)?
    };
    Ok(
        match live_formula((at, text), (d_col, d_row), ctx, report)? {
            Some(f) => json!({ "f": f, "v": cached }),
            None => frozen_external(cached),
        },
    )
}

/// The formula text to store, parsed and checked; `None` if the cell is just
/// its cached value (an external formula that cannot stay a formula).
fn live_formula(
    (at, text): (&Site<'_>, &str),
    (d_col, d_row): (i64, i64),
    (wb, names, imported): (&Workbook, &Names, &HashSet<String>),
    report: &mut Report,
) -> Result<Option<String>, ModelError> {
    // Names are substituted first, so a name that points into an external
    // workbook counts as external; an external formula may also use names
    // this workbook does not define.
    let sub = match names.apply(at, text) {
        Err(ModelError::UnresolvedName { .. }) if is_external(text) => text.to_owned(),
        other => other?,
    };
    let sub = if is_external(&sub) {
        let Some(f) = inline_external((at, wb), report, &sub, (d_col, d_row)) else {
            return Ok(None);
        };
        f
    } else {
        sub
    };
    let parsed = if (d_col, d_row) == (0, 0) {
        xlcalc::parse(&sub).map(|_| sub)
    } else {
        xlcalc::translate(&sub, d_col, d_row)
    };
    let f = parsed.map_err(|e| parse_error(at, e))?;
    refuse_skipped_sheets(at, &f, imported)?;
    Ok(Some(f))
}

/// The formula text of a formula cell (a shared-formula child is derived from
/// its master) and the offset from the cell that holds it.
fn shared_source<'c>(
    at: &Site<'c>,
    masters: &mut Masters,
) -> Result<Option<(&'c str, i64, i64)>, ModelError> {
    masters.source(at.cell).map_err(|source| match source {
        SharedError::OutsideRange => ModelError::SharedChildOutsideRange {
            sheet: at.sheet(),
            cell: at.addr(),
        },
        source => ModelError::Shared {
            sheet: at.sheet(),
            cell: at.addr(),
            source,
        },
    })
}

/// An external formula is recorded for the report, then kept as a formula
/// only if inlining its cached external values leaves one.
fn inline_external(
    (at, wb): (&Site<'_>, &Workbook),
    report: &mut Report,
    sub: &str,
    delta: (i64, i64),
) -> Option<String> {
    report.external_refs.push(ExternalRef {
        sheet: at.sheet(),
        cell: at.addr(),
        formula: sub.to_owned(),
    });
    // A formula that mixes external references with references to this
    // workbook stays a formula: the external cells become their cached
    // values, the rest recalculates (`Z234 = [14]...!$F$29*I234*H234` is
    // a rate times a length). A formula made of external references
    // only, or one that cannot be resolved, is its cached value.
    external::inlined(wb, sub, delta)
}

/// What an unresolvable external formula is: its cached value.
fn frozen_external(cached: Value) -> Value {
    if cached.is_null() {
        json!({ "e": "#N/A" })
    } else {
        cached
    }
}

/// A formula may read only sheets that are imported.
fn refuse_skipped_sheets(
    at: &Site<'_>,
    f: &str,
    imported: &HashSet<String>,
) -> Result<(), ModelError> {
    for target in xlcalc::referenced_sheets(f).map_err(|e| parse_error(at, e))? {
        if !imported.contains(&target.to_lowercase()) {
            return Err(ModelError::ReferencesSkippedSheet {
                sheet: at.sheet(),
                cell: at.addr(),
                target,
            });
        }
    }
    Ok(())
}
