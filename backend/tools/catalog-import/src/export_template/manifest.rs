//! Classification of formulas for the cell manifest (the types live in `export-model`).

use export_model::CellClass;
use xlcalc::ParseError;

use crate::report::is_external;

/// True if `name` is one of `kept` (sheet names compare case-insensitively).
pub(super) fn is_kept(kept: &[&str], name: &str) -> bool {
    let name = name.to_lowercase();
    kept.iter().any(|k| k.to_lowercase() == name)
}

/// Class of a formula given with names substituted and shared groups unshared.
///
/// # Errors
/// A formula that does not parse.
pub(super) fn classify(formula: &str, kept: &[&str]) -> Result<CellClass, ParseError> {
    if is_external(formula) {
        return Ok(CellClass::FormulaExternal);
    }
    let foreign = xlcalc::referenced_sheets(formula)?
        .iter()
        .any(|s| !is_kept(kept, s));
    Ok(if foreign {
        CellClass::FormulaDerived
    } else {
        CellClass::FormulaSelfContained
    })
}
