//! What to write into each cell of one sheet.

use std::collections::HashMap;

use export_model::{
    CellClass, ExportTemplate, ManifestCell, ManifestSheet, ValueType, source_row, template_row,
};
use xlcalc::{Evaluator, SheetId, Value, addr::parse_a1};

use crate::error::CalcFailure;

/// The value of a rewritten cell.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Written {
    /// No value (a blanked cell).
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct CellOut {
    pub value: Written,
    /// Keep the template's `<f>` (class A); otherwise the cell is a plain value.
    pub keep_formula: bool,
}

/// `(col, row)` -> new content of the cell. Cells that stay are not listed.
pub(super) type Plan = HashMap<(u32, u32), CellOut>;

/// Most characters a spreadsheet cell holds.
pub(super) const CELL_CHARS: usize = 32_767;

/// XML 1.0 allows only some control characters; the rest are dropped.
pub(super) fn xml_safe(s: &str) -> String {
    s.chars()
        .filter(|c| {
            matches!(
                c,
                '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..
            )
        })
        .collect()
}

fn text(template: &ExportTemplate, s: &str) -> Written {
    Written::Text(xml_safe(&template.scrub_text(s)))
}

fn model_error(ev: &Evaluator<'_>, label: String, error: String) -> CalcFailure {
    CalcFailure::ModelError {
        cell: label,
        error,
        detail: format!("evaluator diagnostics: {:?}", ev.diagnostics()),
    }
}

/// What planning one manifest sheet needs besides the evaluator.
pub(super) struct SheetCtx<'a> {
    pub template: &'a ExportTemplate,
    pub sheet: &'a ManifestSheet,
    pub id: SheetId,
    pub sets: &'a HashMap<(SheetId, u32, u32), Value>,
}

/// Plans the sheet: user-set cells and every manifest formula cell.
pub(super) fn plan_sheet(ev: &mut Evaluator<'_>, ctx: &SheetCtx<'_>) -> Result<Plan, CalcFailure> {
    let mut plan = Plan::new();
    for cell in &ctx.sheet.cells {
        let (col, at) = parse_a1(&cell.addr).ok_or_else(|| {
            CalcFailure::Internal(format!("bad address {} in the manifest", cell.addr))
        })?;
        // The model keeps the addresses of the original sheet.
        let row = source_row(&ctx.sheet.deleted_rows, at);
        if let Some(out) = planned_cell(ev, ctx, cell, (col, row))? {
            plan.insert((col, at), out);
        }
    }
    add_unlisted_sets(&mut plan, ctx);
    Ok(plan)
}

/// What one manifest cell becomes; `None` leaves a constant as it is.
fn planned_cell(
    ev: &mut Evaluator<'_>,
    ctx: &SheetCtx<'_>,
    cell: &ManifestCell,
    (col, row): (u32, u32),
) -> Result<Option<CellOut>, CalcFailure> {
    if let Some(v) = ctx.sets.get(&(ctx.id, col, row)) {
        return Ok(Some(CellOut {
            value: set_value(ctx.template, v),
            keep_formula: false,
        }));
    }
    if cell.blanked {
        return Ok(Some(CellOut {
            value: Written::Empty,
            keep_formula: false,
        }));
    }
    if cell.class == CellClass::Constant {
        return Ok(None);
    }
    computed_cell(ev, ctx, cell, (col, row)).map(Some)
}

/// Cells the parameters set that the manifest does not list (an empty
/// override cell).
fn add_unlisted_sets(plan: &mut Plan, ctx: &SheetCtx<'_>) {
    for (&(sheet_id, col, row), v) in ctx.sets {
        if let (true, Some(row)) = (
            sheet_id == ctx.id,
            template_row(&ctx.sheet.deleted_rows, row),
        ) {
            plan.entry((col, row)).or_insert_with(|| CellOut {
                value: set_value(ctx.template, v),
                keep_formula: false,
            });
        }
    }
}

/// A manifest formula cell, valued by the model.
fn computed_cell(
    ev: &mut Evaluator<'_>,
    ctx: &SheetCtx<'_>,
    cell: &ManifestCell,
    (col, row): (u32, u32),
) -> Result<CellOut, CalcFailure> {
    let label = format!("{}!{}", ctx.sheet.name, cell.addr);
    let v = ev.value(ctx.id, col, row);
    let value = written_value(ctx.template, cell, v).map_err(|why| model_error(ev, label, why))?;
    Ok(CellOut {
        value,
        keep_formula: cell.class == CellClass::FormulaSelfContained,
    })
}

/// A computed value as written, or why the file cannot take it.
fn written_value(
    template: &ExportTemplate,
    cell: &ManifestCell,
    v: Value,
) -> Result<Written, String> {
    match v {
        Value::Number(n) if n.is_finite() => Ok(Written::Number(n)),
        Value::Number(_) => Err("non-finite number".to_owned()),
        Value::Text(s) => computed_text(template, &s),
        Value::Bool(b) => Ok(Written::Bool(b)),
        Value::Empty if cell.value_type == ValueType::Text => Ok(text(template, "")),
        Value::Empty => Ok(Written::Number(0.0)),
        Value::Error(e) => Err(e.as_str().to_owned()),
    }
}

/// A text result as written, or why it does not fit a cell.
fn computed_text(template: &ExportTemplate, s: &str) -> Result<Written, String> {
    match text(template, s) {
        Written::Text(t) if t.chars().count() > CELL_CHARS => {
            Err("text longer than a spreadsheet cell".to_owned())
        }
        w => Ok(w),
    }
}

fn set_value(template: &ExportTemplate, v: &Value) -> Written {
    match v {
        Value::Number(n) => Written::Number(*n),
        Value::Text(s) => text(template, s),
        Value::Bool(b) => Written::Bool(*b),
        Value::Empty | Value::Error(_) => Written::Empty,
    }
}
