//! Parts around the sheets: workbook level parts, document properties, drawings.

use std::collections::BTreeMap;

use export_model::ScrubRules;

use super::ExportTemplateError;
use super::package::{CT_PATH, ContentTypes, Package, Rel, parse_rels, rels_path, render_rels};
use super::rows::RowCut;
use super::sanitize::{self, ScrubMarkup};
use super::strings::StringsBuilder;
use super::workbook::{self, SheetEntry};

const REL_OFFICE_DOC: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const REL_CORE: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const REL_APP: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
const CT_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const CT_APP: &str = "application/vnd.openxmlformats-officedocument.extended-properties+xml";

/// Workbook level parts: shared strings, styles, theme, `workbook.xml` and its
/// relationships.
pub(super) fn workbook_parts(
    pkg: &mut Package,
    (src, entries): (&workbook::Source, &[&SheetEntry]),
    (builder, scrub): (&StringsBuilder<'_>, &ScrubRules),
    parts: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), ExportTemplateError> {
    let wb_rels = workbook_rels(pkg, (src, entries), (builder, scrub), parts)?;
    parts.insert(
        "xl/workbook.xml".to_owned(),
        src.render(entries)?.into_bytes(),
    );
    parts.insert(
        rels_path("xl/workbook.xml"),
        render_rels(&wb_rels).into_bytes(),
    );

    Ok(())
}

/// The relationships of `workbook.xml`: the kept sheets and the parts copied
/// into `parts` on the way (shared strings, styles, theme).
fn workbook_rels(
    pkg: &mut Package,
    (src, entries): (&workbook::Source, &[&SheetEntry]),
    (builder, scrub): (&StringsBuilder<'_>, &ScrubRules),
    parts: &mut BTreeMap<String, Vec<u8>>,
) -> Result<Vec<Rel>, ExportTemplateError> {
    let mut wb_rels: Vec<Rel> = Vec::new();
    for e in entries {
        wb_rels.extend(src.rels.iter().filter(|r| r.id == e.rid).cloned());
    }
    for r in &src.rels {
        let Some(target) = r.resolved.as_deref() else {
            continue;
        };
        if r.is("/sharedStrings") {
            parts.insert(target.to_owned(), builder.render(scrub).into_bytes());
        } else if (r.is("/styles") || r.is("/theme")) && pkg.has(target) {
            parts.insert(target.to_owned(), pkg.bytes(target)?);
        } else {
            continue;
        }
        wb_rels.push(r.clone());
    }
    Ok(wb_rels)
}

/// Document properties, root relationships and content types.
pub(super) fn add_document_parts(
    parts: &mut BTreeMap<String, Vec<u8>>,
    pkg: &mut Package,
) -> Result<(), ExportTemplateError> {
    parts.insert(
        "docProps/core.xml".to_owned(),
        sanitize::core_properties().into_bytes(),
    );
    parts.insert(
        "docProps/app.xml".to_owned(),
        sanitize::app_properties().into_bytes(),
    );
    let root_rels: Vec<Rel> = [
        ("rId1", REL_OFFICE_DOC, "xl/workbook.xml"),
        ("rId2", REL_CORE, "docProps/core.xml"),
        ("rId3", REL_APP, "docProps/app.xml"),
    ]
    .into_iter()
    .map(|(id, ty, target)| Rel {
        id: id.to_owned(),
        ty: ty.to_owned(),
        target: target.to_owned(),
        resolved: Some(target.to_owned()),
    })
    .collect();
    parts.insert(
        "_rels/.rels".to_owned(),
        render_rels(&root_rels).into_bytes(),
    );

    let mut types = ContentTypes::parse(&pkg.text(CT_PATH)?)?;
    types
        .overrides
        .insert("/docProps/core.xml".to_owned(), CT_CORE.to_owned());
    types
        .overrides
        .insert("/docProps/app.xml".to_owned(), CT_APP.to_owned());
    let ct = types.render_for(parts.keys());
    parts.insert(CT_PATH.to_owned(), ct.into_bytes());
    Ok(())
}

/// The images a drawing points at that exist in the package.
fn drawing_images(
    pkg: &mut Package,
    drawing_rels: &str,
    drawing: &str,
) -> Result<Vec<Rel>, ExportTemplateError> {
    Ok(parse_rels(&pkg.text(drawing_rels)?, drawing)?
        .into_iter()
        .filter(|i| {
            (i.is("/image") || i.is("/hdphoto"))
                && i.resolved.as_deref().is_some_and(|p| pkg.has(p))
        })
        .collect())
}

/// One drawing, cleaned and shifted with the row cut, and its images.
fn copy_drawing(
    pkg: &mut Package,
    (drawing, sheet): (&str, &str),
    (scrub, cut): (&ScrubRules, RowCut<'_>),
    parts: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), ExportTemplateError> {
    parts.insert(
        drawing.to_owned(),
        cut.drawing(sheet, &scrub.clean_drawing(&pkg.text(drawing)?)?)
            .into_bytes(),
    );
    let drawing_rels = rels_path(drawing);
    if !pkg.has(&drawing_rels) {
        return Ok(());
    }
    let images = drawing_images(pkg, &drawing_rels, drawing)?;
    for media in images.iter().filter_map(|i| i.resolved.as_deref()) {
        parts.insert(media.to_owned(), pkg.bytes(media)?);
    }
    parts.insert(drawing_rels, render_rels(&images).into_bytes());
    Ok(())
}

/// The drawings of a sheet with their images; every other relationship of the
/// sheet (printer settings, VML, OLE packages, comments) is not carried over.
pub(super) fn copy_drawings(
    pkg: &mut Package,
    (sheet_part, sheet): (&str, &str),
    (scrub, cut): (&ScrubRules, RowCut<'_>),
    parts: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), ExportTemplateError> {
    let rels_part = rels_path(sheet_part);
    if !pkg.has(&rels_part) {
        return Ok(());
    }
    let rels: Vec<Rel> = parse_rels(&pkg.text(&rels_part)?, sheet_part)?
        .into_iter()
        .filter(|r| r.is("/drawing") && r.resolved.as_deref().is_some_and(|p| pkg.has(p)))
        .collect();
    for drawing in rels.iter().filter_map(|r| r.resolved.as_deref()) {
        copy_drawing(pkg, (drawing, sheet), (scrub, cut), parts)?;
    }
    if !rels.is_empty() {
        parts.insert(rels_part, render_rels(&rels).into_bytes());
    }
    Ok(())
}
