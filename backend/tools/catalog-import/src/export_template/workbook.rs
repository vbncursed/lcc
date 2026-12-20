//! `xl/workbook.xml` of the source and the rewritten one: three sheets, no
//! defined names, no external references.

use super::ExportTemplateError;
use super::package::{Package, Rel, parse_rels};
use super::xml::{Child, attr_value, attrs_of, edit_start, split, tag};
use crate::xlsx::{XlsxError, resolve_target as resolve};

#[derive(Debug, Clone)]
pub(super) struct SheetEntry {
    pub name: String,
    pub sheet_id: String,
    pub rid: String,
    /// Package path of the sheet part.
    pub part: String,
}

pub(super) struct Source {
    xml: String,
    pub sheets: Vec<SheetEntry>,
    pub rels: Vec<Rel>,
}

const WORKBOOK: &str = "xl/workbook.xml";

pub(super) fn read(pkg: &mut Package) -> Result<Source, ExportTemplateError> {
    let xml = pkg.text(WORKBOOK)?;
    let rels_part = super::package::rels_path(WORKBOOK);
    let rels = parse_rels(&pkg.text(&rels_part)?, WORKBOOK)?;
    let mut sheets = Vec::new();
    for c in split(&xml)?.children {
        if c.local() == "sheets" {
            for s in split(c.raw)?.children {
                sheets.extend(sheet_entry(s.raw, &rels)?);
            }
        }
    }
    Ok(Source { xml, sheets, rels })
}

/// The entry of one `<sheet>`; `None` if it lacks a name or a relationship id.
fn sheet_entry(raw: &str, rels: &[Rel]) -> Result<Option<SheetEntry>, ExportTemplateError> {
    let a = attrs_of(raw)?;
    let (Some(name), Some(rid)) = (attr_value(&a, "name"), attr_value(&a, "r:id")) else {
        return Ok(None);
    };
    let rel = rels
        .iter()
        .find(|r| r.id == rid)
        .ok_or_else(|| XlsxError::MissingPart(format!("relationship {rid}")))?;
    let part = rel
        .resolved
        .clone()
        .unwrap_or_else(|| resolve(WORKBOOK, &rel.target));
    Ok(Some(SheetEntry {
        name: name.to_owned(),
        sheet_id: attr_value(&a, "sheetId").unwrap_or("1").to_owned(),
        rid: rid.to_owned(),
        part,
    }))
}

/// `<bookViews>` without the active-tab and first-sheet pins.
fn book_views(raw: &str) -> Result<String, ExportTemplateError> {
    let mut views = String::new();
    let inner = split(raw)?;
    for v in &inner.children {
        views.push_str(&edit_start(v.raw, |a| {
            a.retain(|(k, _)| k != "activeTab" && k != "firstSheet");
        })?);
    }
    Ok(format!("{}{views}{}", inner.head, inner.tail))
}

fn sheets_tag(kept: &[&SheetEntry]) -> String {
    let mut out = String::from("<sheets>");
    for s in kept {
        let attrs = vec![
            ("name".to_owned(), s.name.clone()),
            ("sheetId".to_owned(), s.sheet_id.clone()),
            ("r:id".to_owned(), s.rid.clone()),
        ];
        out.push_str(&tag("sheet", &attrs, true));
    }
    out.push_str("</sheets>");
    out
}

/// `<calcPr>` that makes Excel recalculate on load.
fn full_calc_on_load(raw: &str) -> Result<String, ExportTemplateError> {
    edit_start(raw, |a| {
        a.retain(|(k, _)| k != "fullCalcOnLoad");
        a.push(("fullCalcOnLoad".to_owned(), "1".to_owned()));
    })
}

impl Source {
    /// A workbook of the given sheets: view and calculation settings kept,
    /// everything that names removed sheets, paths or external files dropped.
    pub fn render(&self, kept: &[&SheetEntry]) -> Result<String, ExportTemplateError> {
        let doc = split(&self.xml)?;
        let mut out = String::from(doc.head);
        for c in &doc.children {
            out.push_str(&kept_child(c, kept)?);
        }
        if !doc.children.iter().any(|c| c.local() == "calcPr") {
            out.push_str("<calcPr fullCalcOnLoad=\"1\"/>");
        }
        out.push_str(doc.tail);
        Ok(out)
    }
}

fn kept_child(c: &Child<'_>, kept: &[&SheetEntry]) -> Result<String, ExportTemplateError> {
    match c.local() {
        "workbookPr" => Ok(c.raw.to_owned()),
        "bookViews" => book_views(c.raw),
        "sheets" => Ok(sheets_tag(kept)),
        "calcPr" => full_calc_on_load(c.raw),
        _ => Ok(String::new()),
    }
}
