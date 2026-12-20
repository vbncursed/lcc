//! One worksheet part: cells rewritten, parts that point at removed sheets or
//! at removed package parts dropped, the rest copied as written.

use super::ExportTemplateError;
use super::cell::{CellRewriter, Env};
use export_model::{ManifestCell, template_row};

use super::elements;
use super::rows::Fate;
use super::strings::StringsBuilder;
use super::validation::ListResolver;
use super::xml::{Child, attr_value, attrs_of, edit_start, split};

pub(super) struct SheetOut {
    pub xml: String,
    pub cells: Vec<ManifestCell>,
    /// Cells of the cleared ranges that named a removed sheet.
    pub clear_hits: usize,
    /// Rules dropped because of the row cut, for the import report.
    pub notes: Vec<String>,
}

/// Elements that carry relationships to parts that are not kept (OLE objects,
/// legacy VML, controls, tables) or that are rebuilt elsewhere.
const DROPPED: [&str; 8] = [
    "oleObjects",
    "legacyDrawing",
    "legacyDrawingHF",
    "controls",
    "picture",
    "tableParts",
    "webPublishItems",
    "AlternateContent",
];

/// Elements that follow `dataValidations` in the schema order.
const AFTER_VALIDATIONS: [&str; 20] = [
    "hyperlinks",
    "printOptions",
    "pageMargins",
    "pageSetup",
    "headerFooter",
    "rowBreaks",
    "colBreaks",
    "customProperties",
    "cellWatches",
    "ignoredErrors",
    "smartTags",
    "drawing",
    "legacyDrawing",
    "legacyDrawingHF",
    "picture",
    "oleObjects",
    "controls",
    "webPublishItems",
    "tableParts",
    "extLst",
];

pub(super) fn rewrite(
    env: &Env<'_>,
    strings: &mut StringsBuilder<'_>,
    lists: &mut ListResolver<'_>,
    src: &str,
) -> Result<SheetOut, ExportTemplateError> {
    let doc = split(src)?;
    refuse_unmovable(env, &doc.children)?;
    let mut notes = Vec::new();
    let validations = elements::validations(env, &doc.children, lists, &mut notes)?;
    let mut rewriter = CellRewriter::new(env);
    let mut out = String::from(doc.head);
    // The rebuilt validations go before the first element that follows them
    // in the schema order (or where the old ones stood).
    let mut pending = validations.is_some();
    for child in &doc.children {
        let name = child.local();
        if pending && precedes_validations(name) {
            out.push_str(validations.as_deref().unwrap_or_default());
            pending = false;
        }
        out.push_str(&element(env, child, (&mut rewriter, strings), &mut notes)?);
    }
    if pending {
        out.push_str(validations.as_deref().unwrap_or_default());
    }
    out.push_str(doc.tail);
    notes.extend(rewriter.notes);
    Ok(SheetOut {
        xml: out,
        cells: rewriter.cells,
        clear_hits: rewriter.clear_hits,
        notes,
    })
}

/// An element before which the rebuilt validations go: the old ones or the
/// first element that follows them in the schema order.
fn precedes_validations(name: &str) -> bool {
    name == "dataValidations" || AFTER_VALIDATIONS.contains(&name)
}

/// One top-level element of the worksheet as it appears in the template.
fn element(
    env: &Env<'_>,
    child: &Child<'_>,
    (rewriter, strings): (&mut CellRewriter<'_>, &mut StringsBuilder<'_>),
    notes: &mut Vec<String>,
) -> Result<String, ExportTemplateError> {
    match child.local() {
        "sheetData" => sheet_data(env, child, rewriter, strings),
        "conditionalFormatting" => conditional(env, child.raw, notes),
        name => plain_element(env, name, child.raw),
    }
}

/// An element that is copied, edited or dropped without the cell rewriter.
fn plain_element(env: &Env<'_>, name: &str, raw: &str) -> Result<String, ExportTemplateError> {
    match name {
        "dimension" => env.cut.dimension(env.sheet, raw),
        "mergeCells" => env.cut.merge_cells(env.sheet, raw),
        "ignoredErrors" => env.cut.ignored_errors(env.sheet, raw),
        "hyperlinks" => elements::hyperlinks(env, raw),
        "extLst" => elements::ext_list(raw, env.kept),
        "pageSetup" => edit_start(raw, |a| a.retain(|(k, _)| k != "r:id")),
        "dataValidations" => Ok(String::new()),
        n if DROPPED.contains(&n) => Ok(String::new()),
        _ => Ok(raw.to_owned()),
    }
}

/// A conditional format, unless it reads a removed sheet or is cut away.
fn conditional(
    env: &Env<'_>,
    raw: &str,
    notes: &mut Vec<String>,
) -> Result<String, ExportTemplateError> {
    if elements::has_foreign_formula(raw, "formula", env.kept)? {
        return Ok(String::new());
    }
    Ok(match env.cut.conditional(env.sheet, raw)? {
        Fate::Kept(cf) => cf,
        Fate::Dropped(why) => {
            notes.push(format!("{}: {why}", env.sheet));
            String::new()
        }
    })
}

/// Elements that hold row references and are copied as written. Their rows
/// would point at the wrong place after a cut, so a sheet with cut rows that
/// has one is refused instead of exported wrong (the model sheet of the real
/// workbook has none; `selection` and `pane` are only cosmetic and stay).
fn refuse_unmovable(env: &Env<'_>, children: &[Child<'_>]) -> Result<(), ExportTemplateError> {
    if env.cut.on(env.sheet).is_empty() {
        return Ok(());
    }
    for c in children {
        let name = c.local();
        let x14 = name == "extLst"
            && (c.raw.contains("conditionalFormatting") || c.raw.contains("sparkline"));
        if x14 || ["autoFilter", "rowBreaks", "sortState", "protectedRanges"].contains(&name) {
            return Err(ExportTemplateError::CutSheetElement {
                sheet: env.sheet.to_owned(),
                element: name.to_owned(),
            });
        }
    }
    Ok(())
}

/// What happens to a `<row>` of the model sheet.
enum RowFate {
    /// No `r` attribute: copied as is.
    Unnumbered,
    /// Marked «Удалить»: dropped.
    Cut,
    /// Kept, renumbered to this row.
    Moved(u32),
}

fn sheet_data(
    env: &Env<'_>,
    child: &Child<'_>,
    rewriter: &mut CellRewriter<'_>,
    strings: &mut StringsBuilder<'_>,
) -> Result<String, ExportTemplateError> {
    let data = split(child.raw)?;
    let mut out = String::from(data.head);
    for row in &data.children {
        if row.local() == "row" {
            out.push_str(&rewrite_row(env, row.raw, rewriter, strings)?);
        } else {
            out.push_str(row.raw);
        }
    }
    out.push_str(data.tail);
    Ok(out)
}

fn row_fate(env: &Env<'_>, head: &str) -> Result<RowFate, ExportTemplateError> {
    let source: Option<u32> = attr_value(&attrs_of(head)?, "r").and_then(|n| n.parse().ok());
    Ok(
        match source.map(|n| template_row(env.cut.on(env.sheet), n)) {
            None => RowFate::Unnumbered,
            Some(None) => RowFate::Cut,
            Some(Some(at)) => RowFate::Moved(at),
        },
    )
}

/// One `<row>`: renumbered, dropped (empty string) or copied.
fn rewrite_row(
    env: &Env<'_>,
    raw: &str,
    rewriter: &mut CellRewriter<'_>,
    strings: &mut StringsBuilder<'_>,
) -> Result<String, ExportTemplateError> {
    let r = split(raw)?;
    let fate = row_fate(env, r.head)?;
    // A cut row still goes through the rewriter: it may hold the master
    // of a shared formula the rows below use. Its strings are not kept
    // (cut rows are few, so a scratch copy is cheap).
    let mut scratch;
    let strings: &mut StringsBuilder<'_> = if matches!(fate, RowFate::Cut) {
        scratch = strings.clone();
        &mut scratch
    } else {
        &mut *strings
    };
    let kept_cells = rewriter.cells.len();
    let cells = rewrite_cells(&r.children, rewriter, strings)?;
    let head = match fate {
        RowFate::Unnumbered => r.head.to_owned(),
        RowFate::Cut => {
            rewriter.cells.truncate(kept_cells);
            return Ok(String::new());
        }
        RowFate::Moved(at) => edit_start(r.head, |a| {
            a.iter_mut()
                .filter(|(k, _)| k == "r")
                .for_each(|(_, v)| *v = at.to_string());
        })?,
    };
    Ok(format!("{head}{cells}{}", r.tail))
}

fn rewrite_cells(
    children: &[Child<'_>],
    rewriter: &mut CellRewriter<'_>,
    strings: &mut StringsBuilder<'_>,
) -> Result<String, ExportTemplateError> {
    let mut cells = String::new();
    for c in children {
        if c.local() == "c" {
            cells.push_str(&rewriter.rewrite(c.raw, strings)?);
        } else {
            cells.push_str(c.raw);
        }
    }
    Ok(cells)
}
