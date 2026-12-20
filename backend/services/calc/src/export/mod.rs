//! Excel export: the sanitised template with the user's inputs and freshly
//! computed values.
//!
//! Per cell of the manifest (spec §4): constants stay, the cells the
//! parameters set take the user's value, live formulas (class A) keep their
//! formula with a fresh cached value, derived and external ones (B, C) become
//! plain typed values, blanked cells are written empty and never evaluated.
//! The three sheet parts are rewritten as a stream (`patch`), the package is
//! written deterministically (`package`) and scanned for content that must
//! never leave the building (`scan`).

mod cells;
mod package;
mod patch;
mod scan;
mod scrub;

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value as Json};

use export_model::ExportTemplate;
use xlcalc::Value;

use crate::{
    error::CalcFailure,
    model::{CalcModel, FieldState, FieldValue},
};

pub use scan::{Finding, scan_forbidden};

type Cell = (xlcalc::SheetId, u32, u32);

fn internal(what: impl std::fmt::Display) -> CalcFailure {
    CalcFailure::Internal(what.to_string())
}

impl CalcModel {
    /// Builds the `.xlsx` for `params` (same validation as
    /// [`calculate`](Self::calculate)). The bytes are deterministic for the
    /// same model and inputs.
    ///
    /// # Errors
    /// [`CalcFailure::InvalidParam`] for a bad parameter;
    /// [`CalcFailure::ModelError`] if a cell the file takes a value from
    /// evaluates to an error; [`CalcFailure::NoExportTemplate`] if the
    /// catalog version has no template; [`CalcFailure::Internal`] for a
    /// broken template or a finding of the forbidden-content scan.
    pub fn export(&self, params: &Map<String, Json>) -> Result<Vec<u8>, CalcFailure> {
        self.export_with_fields(params).map(|(bytes, _)| bytes)
    }

    /// Builds the workbook and captures the effective fields from its evaluator.
    ///
    /// # Errors
    /// Returns the same errors as [`Self::export`].
    pub fn export_with_fields(
        &self,
        params: &Map<String, Json>,
    ) -> Result<(Vec<u8>, BTreeMap<String, FieldState>), CalcFailure> {
        let template = self
            .export_template()
            .ok_or(CalcFailure::NoExportTemplate)?;
        let set = self.override_cells(params)?;
        let set = write_safe_text(template, set)?;
        let sets: HashMap<_, _> = set.iter().cloned().collect();
        let (model, _) = self.parts();
        let mut ev = model.evaluator(set.into_iter().collect());

        let mut replaced = rewrite_sheets(&mut ev, template, model, &sets)?;
        if let Some(shared) = template.parts.get("xl/sharedStrings.xml") {
            replaced.insert(
                "xl/sharedStrings.xml".into(),
                scrub::scrub_text_nodes(shared, &template.scrub).map_err(internal)?,
            );
        }
        for d in ev.diagnostics() {
            tracing::debug!(?d, "evaluator diagnostic");
        }
        let mut fields = self.fields(&mut ev);
        scrub_fields(template, &mut fields);
        let bytes = package::assemble(template, &replaced).map_err(internal)?;
        reject_forbidden(&bytes, template)?;
        Ok((bytes, fields))
    }
}

fn scrub_fields(template: &ExportTemplate, fields: &mut BTreeMap<String, FieldState>) {
    let clean = |text: &mut String| *text = cells::xml_safe(&template.scrub_text(text));
    for state in fields.values_mut() {
        match state.effective.as_mut() {
            Some(FieldValue::One(text)) => clean(text),
            Some(FieldValue::Many(items)) => items.iter_mut().for_each(clean),
            None => {}
        }
    }
}

/// New XML of every manifest sheet part, by part path.
fn rewrite_sheets(
    ev: &mut xlcalc::Evaluator<'_>,
    template: &ExportTemplate,
    model: &xlcalc::Model,
    sets: &HashMap<Cell, Value>,
) -> Result<BTreeMap<String, Vec<u8>>, CalcFailure> {
    let kept: Vec<&str> = template
        .manifest
        .sheets
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    let mut replaced = BTreeMap::new();
    for sheet in &template.manifest.sheets {
        let ctx = cells::SheetCtx {
            template,
            sheet,
            id: sheet_id(model, &sheet.name)?,
            sets,
        };
        replaced.insert(sheet.part_path.clone(), rewrite_sheet(ev, &ctx, &kept)?);
    }
    Ok(replaced)
}

fn sheet_id(model: &xlcalc::Model, name: &str) -> Result<xlcalc::SheetId, CalcFailure> {
    model
        .sheet_id(name)
        .ok_or_else(|| internal(format!("model has no sheet {name}")))
}

/// The new XML of one sheet part, its formulas checked against `kept`.
fn rewrite_sheet(
    ev: &mut xlcalc::Evaluator<'_>,
    ctx: &cells::SheetCtx<'_>,
    kept: &[&str],
) -> Result<Vec<u8>, CalcFailure> {
    let (template, sheet) = (ctx.template, ctx.sheet);
    let plan = cells::plan_sheet(ev, ctx)?;
    let part = template
        .parts
        .get(&sheet.part_path)
        .ok_or_else(|| internal(format!("template lacks {}", sheet.part_path)))?;
    let clean = scrub::scrub_text_nodes(part, &template.scrub)
        .map_err(|e| internal(format!("sheet {}: {e}", sheet.name)))?;
    let patched = patch::rewrite(&clean, &plan)
        .map_err(|e| internal(format!("sheet {}: {e}", sheet.name)))?;
    check_formulas(&sheet.name, &patched.formulas, kept)?;
    Ok(patched.xml)
}

fn reject_forbidden(bytes: &[u8], template: &ExportTemplate) -> Result<(), CalcFailure> {
    let findings = scan_forbidden(bytes, &template.scrub);
    if findings.is_empty() {
        return Ok(());
    }
    Err(internal(format!(
        "forbidden content in the export: {findings:?}"
    )))
}

/// The text a user typed goes into the file, so it is cleaned first and must
/// then be clean and fit a cell. The error names the field, never the text.
fn write_safe_text(
    template: &ExportTemplate,
    set: Vec<(&str, Cell, Value)>,
) -> Result<Vec<(Cell, Value)>, CalcFailure> {
    set.into_iter()
        .map(|(field, cell, v)| {
            let Value::Text(s) = v else {
                return Ok((cell, v));
            };
            let invalid = |why: &str| CalcFailure::InvalidParam {
                field: field.to_owned(),
                why: why.to_owned(),
            };
            if s.chars().count() > cells::CELL_CHARS {
                return Err(invalid("text is longer than a spreadsheet cell allows"));
            }
            let clean = cells::xml_safe(&template.scrub_text(&s));
            if scan::forbidden_text(&clean, &template.scrub) {
                return Err(invalid("text cannot be written to the export file"));
            }
            Ok((cell, Value::Text(clean)))
        })
        .collect()
}

/// Every formula that is left refers to the three sheets only.
fn check_formulas(sheet: &str, formulas: &[String], kept: &[&str]) -> Result<(), CalcFailure> {
    for f in formulas {
        if f.contains('[') {
            return Err(internal(format!(
                "sheet {sheet}: external reference in {f}"
            )));
        }
        let sheets = xlcalc::referenced_sheets(f)
            .map_err(|e| internal(format!("sheet {sheet}: formula {f}: {e}")))?;
        if let Some(bad) = sheets.iter().find(|s| !kept.contains(&s.as_str())) {
            return Err(internal(format!(
                "sheet {sheet}: formula {f} names the sheet {bad}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    #[test]
    fn cleans_default_derived_and_series_effective_values() {
        let template = ExportTemplate {
            parts: BTreeMap::new(),
            manifest: export_model::Manifest::default(),
            scrub: export_model::ScrubRules::new(vec!["Данные".into()]),
        };
        let field = |value| FieldState {
            default: None,
            effective: Some(value),
            hint: None,
        };
        let mut fields = BTreeMap::from([
            ("default".into(), field(FieldValue::one("Данные"))),
            (
                "derived".into(),
                field(FieldValue::one("a\u{1} http://srv.local/x b")),
            ),
            (
                "series".into(),
                field(FieldValue::Many(vec!["Данные".into(), "x\u{2}y".into()])),
            ),
        ]);
        scrub_fields(&template, &mut fields);
        assert_eq!(fields["default"].effective, Some(FieldValue::one("")));
        assert_eq!(fields["derived"].effective, Some(FieldValue::one("a  b")));
        assert_eq!(
            fields["series"].effective,
            Some(FieldValue::Many(vec![String::new(), "xy".into()]))
        );
    }
}
