//! Cell-fill legend, field modes and the structural row patterns.

use crate::xlsx::{Cell, CellKind, Workbook};

use super::FormSchemaError;

/// How the calculator treats a form field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Input,
    Reference,
    Override,
    Series,
}

impl Mode {
    /// The name the schema and the `__binding` table use.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Reference => "reference",
            Self::Override => "override",
            Self::Series => "series",
        }
    }
}

/// Widget kind of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Select,
    Number,
    Text,
}

impl Kind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Number => "number",
            Self::Text => "text",
        }
    }
}

/// A cell fill that matches one of the legend colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fill {
    Input,
    Reference,
}

/// Legend colours read from the sample cells `P6` (input) and `P8` (reference).
pub(super) struct Legend {
    input: String,
    reference: String,
}

impl Legend {
    pub(super) fn read(
        wb: &Workbook,
        p6: Option<&Cell>,
        p8: Option<&Cell>,
    ) -> Result<Self, FormSchemaError> {
        let colour = |cell: Option<&Cell>, name: &str| {
            cell.and_then(|c| fill_of(wb, c))
                .ok_or_else(|| FormSchemaError::LegendMissing {
                    cell: name.to_owned(),
                })
        };
        let input = colour(p6, "P6")?;
        let reference = colour(p8, "P8")?;
        if input == reference {
            return Err(FormSchemaError::LegendCollision);
        }
        Ok(Self { input, reference })
    }

    /// Classifies the fill of `cell`; an absent cell is reported as `at`.
    pub(super) fn classify(
        &self,
        wb: &Workbook,
        cell: Option<&Cell>,
        at: &str,
    ) -> Result<Fill, FormSchemaError> {
        let fill = cell.and_then(|c| fill_of(wb, c));
        match fill.as_deref() {
            Some(f) if f == self.input => Ok(Fill::Input),
            Some(f) if f == self.reference => Ok(Fill::Reference),
            other => Err(FormSchemaError::UnknownFill {
                cell: at.to_owned(),
                fill: other.unwrap_or("none").to_owned(),
            }),
        }
    }
}

/// Solid fill colour of a cell; empty colours count as unknown.
fn fill_of(wb: &Workbook, cell: &Cell) -> Option<String> {
    wb.fill_rgb(cell.style?).filter(|f| !f.is_empty())
}

/// `true` for `IF(Cn<>Dn,Dn,Cn)` with the same `n` everywhere (spaces and
/// `&lt;&gt;` escapes ignored); shared-formula children carry the master's text.
pub(super) fn is_triple_formula(formula: &str) -> bool {
    let f: String = formula
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect();
    let Some(rest) = f.strip_prefix("IF(C") else {
        return false;
    };
    let n: String = rest.chars().take_while(char::is_ascii_digit).collect();
    !n.is_empty() && f == format!("IF(C{n}<>D{n},D{n},C{n})")
}

/// A plain finite number (`-inf`, `-nan` and the like are not).
pub(super) fn is_number(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.')
        && s.parse::<f64>().is_ok_and(f64::is_finite)
}

/// Widget kind a cell's value gives a field (never `Select`; a dropdown
/// overrides it). The one decision behind a field's `kind` and the `type` of
/// its binding: only a number-typed cell holding a number is `Number`.
pub(super) fn value_kind(cell: Option<&Cell>) -> Kind {
    if cell.is_some_and(|c| c.kind == CellKind::Number && is_number(&c.value)) {
        Kind::Number
    } else {
        Kind::Text
    }
}

#[cfg(test)]
mod tests {
    use super::is_number;

    #[test]
    fn is_number_accepts_finite_numbers_only() {
        for ok in ["0", "-1", ".5", "1e3", "3.5E-2", "-0.25"] {
            assert!(is_number(ok), "{ok}");
        }
        for bad in [
            "",
            "-inf",
            "-infinity",
            "-nan",
            "inf",
            "nan",
            "--1",
            "x1",
            "1x",
        ] {
            assert!(!is_number(bad), "{bad}");
        }
    }
}
