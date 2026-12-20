//! The walk over one field row: its kind, options, initial value and binding.

use export_model::number_format::NumberFormat;
use serde_json::{Value, json};

use super::classify::{Fill, Kind, Legend, is_triple_formula, value_kind};
use super::dependent::{Pending, is_indirect};
use super::lists::{ListResolver, covers, spans_rows};
use super::{Binding, FormSchemaError, Mode, get, series, text, triple_mode};
use crate::report::Report;
use crate::xlsx::{Cell, ListValidation, Workbook};

/// Excel stores some numbers with an exponent (`3.5000000000000003E-2`); the
/// schema carries a plain decimal string. Exact (no f64); unrepresentable
/// values stay raw and are reported.
fn plain_decimal(raw: &str, what: &str, report: &mut Report) -> String {
    if !raw.contains(['e', 'E']) {
        return raw.to_owned();
    }
    if let Ok(d) = rust_decimal::Decimal::from_scientific(raw) {
        return d.to_string();
    }
    report.notes.push(format!(
        "form schema: {what}: `{raw}` is not representable as a plain decimal; kept raw"
    ));
    raw.to_owned()
}

/// The column of `cols` whose dropdown `sqref` covers in row `r`.
fn dropdown_col<'a>(cols: &[&'a str], sqref: &str, r: u32) -> &'a str {
    cols.iter()
        .copied()
        .find(|c| covers(sqref, c, r))
        .unwrap_or("C")
}

/// Kind and options of a static or range list validation. A blank source does
/// not restrict input in Excel, so the field falls back to `fallback`, the kind
/// of its value; a source that cannot be read is an error.
fn list_kind(
    (wb, lists): (&Workbook, &mut ListResolver),
    dv: &ListValidation,
    (col, r, fallback): (&str, u32, Kind),
    report: &mut Report,
) -> Result<(Kind, Vec<String>), FormSchemaError> {
    let options = lists.options(wb, dv, &format!("{col}{r}"))?;
    if options.iter().any(|o| !o.trim().is_empty()) {
        return Ok((Kind::Select, options));
    }
    report.notes.push(format!(
        "form schema: {col}{r}: validation `{}`: validation source is empty; treated as \
        unrestricted",
        dv.formula
    ));
    Ok((fallback, Vec::new()))
}

/// What the walk over the field area needs for every field.
pub(super) struct Walk<'a> {
    pub wb: &'a Workbook,
    pub legend: &'a Legend,
    pub validations: Vec<ListValidation>,
    pub lists: ListResolver,
    /// INDIRECT dropdowns, resolved once all rows are read.
    pub pending: Vec<Pending>,
}

impl Walk<'_> {
    /// A caption row (`1 год` ...) and the row of ten shares below it.
    pub fn series_field(
        &self,
        caption: &[Cell],
        shares_row: &[Cell],
        report: &mut Report,
    ) -> Result<(Value, Binding), FormSchemaError> {
        let r = caption[0].row;
        let values: Vec<String> = series::shares(self.wb, self.legend, shares_row, r + 1)?
            .iter()
            .enumerate()
            .map(|(i, v)| {
                plain_decimal(
                    v,
                    &format!("series of row {}, share {}", r + 1, i + 1),
                    report,
                )
            })
            .collect();
        let cells: Vec<String> = series::SHARE_COLS
            .iter()
            .map(|c| format!("{c}{}", r + 1))
            .collect();
        let first_share = shares_row
            .iter()
            .find(|c| series::SHARE_COLS.contains(&c.col.as_str()));
        let binding = Binding {
            id: format!("p{r}"),
            mode: Mode::Series,
            ty: Some(value_kind(first_share).as_str()),
            set: cells.clone(),
            default: None,
            effective: cells,
        };
        let extra = json!({
            "mode": Mode::Series.as_str(), "kind": Kind::Number.as_str(),
            "options": [], "initial": values, "derived": false,
            "advanced": shares_row.first().is_some_and(|c| c.row_hidden),
            "number_format": series_format(self.wb, shares_row),
        });
        Ok((extra, binding))
    }

    /// A single-value field: input, reference or an override triple.
    pub fn scalar_field(
        &mut self,
        row: &[Cell],
        index: usize,
        report: &mut Report,
    ) -> Result<(Value, Binding), FormSchemaError> {
        let r = row[0].row;
        let triple = get(row, "E")
            .and_then(|e| e.formula.as_deref())
            .is_some_and(is_triple_formula);
        let (mode, value_col) = self.mode_and_column(row, r, triple)?;
        // The one decision on number or text: the dropdown, if any, overrides
        // `kind`, the binding keeps this.
        let value = value_kind(get(row, value_col));
        let (kind, options) = self.dropdown(triple, (index, r, value), report)?;
        // Derived (formula) defaults are sample-case values computed from the
        // normatives: the schema carries none of them.
        let derived = get(row, "C").is_some_and(|c| c.formula.is_some());
        let initial = if derived {
            Value::Null
        } else {
            initial_text(row, kind, report)
        };
        let binding = scalar_binding(mode, value, value_col, r);
        let extra = json!({
            "mode": mode.as_str(), "kind": kind.as_str(), "options": options,
            "initial": initial, "derived": derived,
            "advanced": row.first().is_some_and(|c| c.row_hidden),
            "number_format": (kind == Kind::Number).then(|| cell_format(self.wb, get(row, value_col))),
        });
        Ok((extra, binding))
    }
    /// The mode of a single-value row and the column its value is set in.
    fn mode_and_column(
        &self,
        row: &[Cell],
        r: u32,
        triple: bool,
    ) -> Result<(Mode, &'static str), FormSchemaError> {
        if triple {
            return Ok((triple_mode(self.wb, self.legend, row, r)?, "D"));
        }
        let fill = self
            .legend
            .classify(self.wb, get(row, "C"), &format!("C{r}"))?;
        Ok(match fill {
            Fill::Input => (Mode::Input, "C"),
            Fill::Reference => (Mode::Reference, "C"),
        })
    }

    /// Kind and options of the field from its dropdown, if it has one; an
    /// indirect dropdown is queued for [`super::dependent::resolve`].
    fn dropdown(
        &mut self,
        triple: bool,
        (index, r, value): (usize, u32, Kind),
        report: &mut Report,
    ) -> Result<(Kind, Vec<String>), FormSchemaError> {
        // Triples are edited through the alternative cell D; its dropdown
        // wins, then C's.
        let cols: &[&str] = if triple { &["D", "C"] } else { &["C"] };
        let validation = cols
            .iter()
            .find_map(|c| self.validations.iter().find(|v| covers(&v.sqref, c, r)));
        let Some(dv) = validation else {
            return Ok((value, Vec::new()));
        };
        let col = dropdown_col(cols, &dv.sqref, r);
        if is_indirect(&dv.formula) {
            self.pending.push(Pending {
                field: index,
                cell: format!("{col}{r}"),
                formula: dv.formula.clone(),
                multi_row: spans_rows(&dv.sqref),
            });
            return Ok((Kind::Select, Vec::new()));
        }
        list_kind((self.wb, &mut self.lists), dv, (col, r, value), report)
    }
}

fn cell_format(wb: &Workbook, cell: Option<&Cell>) -> NumberFormat {
    cell.map_or(NumberFormat::Unknown, |c| {
        wb.number_format(c.style.unwrap_or(0))
    })
}

fn series_format(wb: &Workbook, row: &[Cell]) -> NumberFormat {
    let mut formats = series::SHARE_COLS
        .iter()
        .map(|col| cell_format(wb, get(row, col)));
    let first = formats.next().unwrap_or(NumberFormat::Unknown);
    if formats.all(|format| format == first) {
        first
    } else {
        NumberFormat::Unknown
    }
}

/// The default shown in the form: cell C as the dropdown options spell it.
fn initial_text(row: &[Cell], kind: Kind, report: &mut Report) -> Value {
    if kind == Kind::Number {
        // The user-facing default is always cell C (D equals it for
        // constants).
        let r = row[0].row;
        return Value::String(plain_decimal(text(row, "C"), &format!("C{r}"), report));
    }
    // Same text as the dropdown options, so the default is one of them.
    Value::String(get(row, "C").map_or_else(String::new, Cell::display_text))
}

fn scalar_binding(mode: Mode, value: Kind, value_col: &str, r: u32) -> Binding {
    let settable = mode != Mode::Reference;
    Binding {
        id: format!("p{r}"),
        mode,
        ty: settable.then(|| value.as_str()),
        set: settable
            .then(|| format!("{value_col}{r}"))
            .into_iter()
            .collect(),
        default: (mode == Mode::Override).then(|| format!("C{r}")),
        effective: vec![if mode == Mode::Override {
            format!("E{r}")
        } else {
            format!("C{r}")
        }],
    }
}
