//! A sanitised template of the kept sheets built from the original workbook package.
//!
//! The template keeps the look of the kept sheets (styles, merges, grouping,
//! hidden rows and columns, panes, images) and nothing else of the book:
//! other sheets, defined names, external links, calc chain, OLE objects,
//! printer settings, unused strings and document metadata are gone. Formulas
//! that read only the kept sheets stay live; formulas that read removed
//! sheets or external books are replaced by their cached values. The
//! [`Manifest`] lists every cell with its class so the exporter can overwrite
//! values later.
// Markup is assembled from small `format!` pieces.
#![allow(clippy::format_push_string)]

use std::collections::BTreeMap;
use std::path::Path;

use crate::export_tables::MODEL_SHEET;
use crate::shared_formulas::SharedError;
use crate::xlsx::{self, XlsxError};

mod cell;
mod cell_raw;
mod elements;
mod manifest;
mod package;
mod parts;
mod refs;
mod rows;
mod sanitize;
mod sheet;
mod strings;
mod validation;
mod workbook;
mod xml;

pub use export_model::{
    CellClass, DeletedRows, ExportTemplate, Manifest, ManifestCell, ManifestSheet, ScrubRules,
    ValueType,
};

use cell::Env;
use package::Package;
use parts::{add_document_parts, copy_drawings, workbook_parts};
use rows::RowCut;
use strings::{SharedStrings, StringsBuilder};
use validation::ListResolver;
use workbook::{SheetEntry, Source};

#[derive(Debug, thiserror::Error)]
pub enum ExportTemplateError {
    #[error(transparent)]
    Xlsx(#[from] XlsxError),
    #[error("cut rows: {0}")]
    CutRows(#[from] export_model::DeletedRowsError),
    #[error("{sheet}!{cell}: {why}")]
    Formula {
        sheet: String,
        cell: String,
        why: String,
    },
    #[error("{sheet}!{cell}: {source}")]
    Shared {
        sheet: String,
        cell: String,
        source: SharedError,
    },
    #[error("{sheet}!{cell}: a kept formula mentions the removed sheet `{name}`")]
    FormulaMentionsRemovedSheet {
        sheet: String,
        cell: String,
        name: String,
    },
    #[error(
        "{sheet}: the cleared block {ranges} no longer names a removed sheet; the workbook has \
        changed, review CLEARED_BLOCKS"
    )]
    ClearedBlockChanged { sheet: String, ranges: String },
    #[error(
        "{sheet}: `{element}` holds row references and the sheet has rows cut; the template cannot \
        move it yet"
    )]
    CutSheetElement { sheet: String, element: String },
    #[error("{sheet}!{cell}: shared string index is missing or out of range")]
    BadSharedString { sheet: String, cell: String },
}

impl From<std::io::Error> for ExportTemplateError {
    fn from(e: std::io::Error) -> Self {
        XlsxError::from(e).into()
    }
}

impl From<zip::result::ZipError> for ExportTemplateError {
    fn from(e: zip::result::ZipError) -> Self {
        XlsxError::from(e).into()
    }
}

/// The deterministic `.xlsx` zip of a template.
pub trait ToXlsx {
    /// The package as an `.xlsx` zip: fixed timestamps, fixed part order.
    ///
    /// # Errors
    /// Fails if the zip cannot be written.
    fn to_xlsx(&self) -> Result<Vec<u8>, ExportTemplateError>;
}

impl ToXlsx for ExportTemplate {
    fn to_xlsx(&self) -> Result<Vec<u8>, ExportTemplateError> {
        package::write_zip(&self.parts)
    }
}

/// Cleared blocks: on the sheet of that name the cells in these ranges are
/// emptied (styled) and marked `blanked`. It is the table of contents of the
/// removed sheets on «0. Инструкция» (docs/calc/export-inventory.md §5):
/// A21:A30 are the link labels, B21:B30 the descriptions of those sheets and
/// A177:A178 leftover link text. The build fails if the block no longer
/// names a removed sheet, so a changed workbook is noticed.
const CLEARED_BLOCKS: [(&str, &[&str]); 1] = [("0. Инструкция", &["A21:B30", "A177:A178"])];

/// Builds the template from the original workbook `path`, keeping `sheets`
/// (in this order).
///
/// # Errors
/// An unreadable package, a missing sheet or a formula the evaluator's parser
/// does not accept.
pub fn build_export_template(
    path: &Path,
    sheets: &[&str],
) -> Result<ExportTemplate, ExportTemplateError> {
    build_export_template_with_notes(path, sheets).map(|(template, _)| template)
}

/// [`build_export_template`] plus the notes for the import report: what the
/// row cut dropped (rules that lay entirely in cut rows).
///
/// # Errors
/// Same as [`build_export_template`].
pub fn build_export_template_with_notes(
    path: &Path,
    sheets: &[&str],
) -> Result<(ExportTemplate, Vec<String>), ExportTemplateError> {
    if !sheets.contains(&MODEL_SHEET) {
        return Err(XlsxError::SheetNotFound(MODEL_SHEET.to_owned()).into());
    }
    let (wb, mut pkg, src) = open_source(path)?;
    let entries = kept_entries(&src, sheets)?;
    let sst_src = shared_strings_of(&mut pkg, &src)?;
    let scrub = removed_sheets_scrub(&src, sheets);
    let mut builder = StringsBuilder::new(&sst_src);

    // Leftover rows of the model sheet are not exported.
    let cut_rows = marked_rows(&wb)?;
    let cut = RowCut {
        sheet: MODEL_SHEET,
        rows: &cut_rows,
    };
    let shared = Shared {
        wb: &wb,
        kept: sheets,
        scrub: &scrub,
        cut,
    };
    let mut out = export_sheets(&entries, &shared, (&mut builder, &mut pkg))?;
    workbook_parts(
        &mut pkg,
        (&src, &entries),
        (&builder, &scrub),
        &mut out.parts,
    )?;
    add_document_parts(&mut out.parts, &mut pkg)?;
    let Output {
        parts,
        manifest,
        notes,
    } = out;
    Ok((
        ExportTemplate {
            parts,
            manifest,
            scrub,
        },
        notes,
    ))
}

/// The rows of the model sheet marked «Удалить».
fn marked_rows(wb: &xlsx::Workbook) -> Result<DeletedRows, ExportTemplateError> {
    Ok(DeletedRows::new(crate::form_schema::delete_marked_rows(
        wb,
        MODEL_SHEET,
    )?)?)
}

/// Scrub rules for the names of the sheets that are not kept.
fn removed_sheets_scrub(src: &Source, kept: &[&str]) -> ScrubRules {
    ScrubRules::new(
        src.sheets
            .iter()
            .map(|s| s.name.clone())
            .filter(|n| !kept.contains(&n.as_str()))
            .collect(),
    )
}

/// The workbook (cells), the package (parts) and the workbook part list of `path`.
fn open_source(path: &Path) -> Result<(xlsx::Workbook, Package, Source), ExportTemplateError> {
    let wb = xlsx::open(path)?;
    let mut pkg = Package::open(path)?;
    let src = workbook::read(&mut pkg)?;
    Ok((wb, pkg, src))
}

/// Every kept sheet, in order, exported into one [`Output`].
fn export_sheets(
    entries: &[&SheetEntry],
    shared: &Shared<'_>,
    (builder, pkg): (&mut StringsBuilder<'_>, &mut Package),
) -> Result<Output, ExportTemplateError> {
    let mut lists = ListResolver::new(shared.wb, shared.kept);
    let mut out = Output::default();
    for e in entries {
        export_sheet(e, shared, (builder, &mut lists, pkg), &mut out)?;
    }
    Ok(out)
}

/// The entries of the kept `sheets`, in that order.
fn kept_entries<'a>(
    src: &'a Source,
    sheets: &[&str],
) -> Result<Vec<&'a SheetEntry>, ExportTemplateError> {
    sheets
        .iter()
        .map(|name| {
            src.sheets.iter().find(|s| s.name == *name).ok_or_else(|| {
                ExportTemplateError::from(XlsxError::SheetNotFound((*name).to_owned()))
            })
        })
        .collect()
}

/// The shared strings of the source package; empty if it has none.
fn shared_strings_of(
    pkg: &mut Package,
    src: &Source,
) -> Result<SharedStrings, ExportTemplateError> {
    let sst_rel = src.rels.iter().find(|r| r.is("/sharedStrings"));
    match sst_rel.and_then(|r| r.resolved.as_deref()) {
        Some(part) => Ok(SharedStrings::parse(&pkg.text(part)?)?),
        None => Ok(SharedStrings::default()),
    }
}

/// What every sheet of the template is built against.
struct Shared<'a> {
    wb: &'a xlsx::Workbook,
    kept: &'a [&'a str],
    scrub: &'a ScrubRules,
    cut: RowCut<'a>,
}

/// The template as it grows, one sheet at a time.
#[derive(Default)]
struct Output {
    parts: BTreeMap<String, Vec<u8>>,
    manifest: Manifest,
    notes: Vec<String>,
}

/// One kept sheet: its rewritten part, its cells in the manifest, its drawings.
fn export_sheet(
    e: &SheetEntry,
    shared: &Shared<'_>,
    (builder, lists, pkg): (&mut StringsBuilder<'_>, &mut ListResolver<'_>, &mut Package),
    out: &mut Output,
) -> Result<(), ExportTemplateError> {
    let clear: &[&str] = CLEARED_BLOCKS
        .iter()
        .find(|(name, _)| *name == e.name)
        .map_or(&[], |(_, ranges)| ranges);
    let names = shared.wb.names_of(&e.name);
    let env = Env {
        sheet: &e.name,
        kept: shared.kept,
        names: &names,
        scrub: shared.scrub,
        clear,
        cut: shared.cut,
    };
    let sheet = sheet::rewrite(&env, builder, lists, &pkg.text(&e.part)?)?;
    if !clear.is_empty() && sheet.clear_hits == 0 {
        return Err(ExportTemplateError::ClearedBlockChanged {
            sheet: e.name.clone(),
            ranges: clear.join(","),
        });
    }
    out.notes.extend(sheet.notes);
    out.parts.insert(e.part.clone(), sheet.xml.into_bytes());
    out.manifest.sheets.push(ManifestSheet {
        name: e.name.clone(),
        part_path: e.part.clone(),
        cells: sheet.cells,
        deleted_rows: DeletedRows::new(shared.cut.on(&e.name).to_vec())?,
    });
    copy_drawings(
        pkg,
        (&e.part, &e.name),
        (shared.scrub, shared.cut),
        &mut out.parts,
    )
}
