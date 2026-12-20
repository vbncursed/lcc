//! The template as rows of two catalog service tables (names start with `__`,
//! so form schema and gateway never expose them).
//!
//! `__export_template`: `{"path", "b64"}` per package part; a part larger
//! than [`PART_CHUNK`] bytes is split into `{"path", "part": n, "b64"}` rows
//! (n from 0, in order). Three more kinds of row carry the rest:
//! `{"path": "__scrub", "json": <ScrubRules>}`,
//! `{"path": "__manifest", "sheets": [{"name", "part_path"}]}` (sheet order
//! and their parts). `__export_cells`: `{"sheet", "addr", "class", "formula"?,
//! "type", "has_cached_value", "blanked"}` per manifest cell.

use std::collections::{BTreeMap, HashSet};

use serde_json::{Map, Value, json};

use base64::{Engine, engine::general_purpose::STANDARD};

mod decode;

use decode::{check_path, decode_parts, part_number};

use crate::{
    CellClass, DeletedRows, ExportTemplate, Manifest, ManifestCell, ManifestSheet, ScrubRules,
};

/// Rows of each path: `None` = the whole part, `Some(n)` = chunk n.
type Chunks<'a> = BTreeMap<&'a str, BTreeMap<Option<u64>, &'a str>>;

pub const TEMPLATE_TABLE: &str = "__export_template";
pub const CELLS_TABLE: &str = "__export_cells";
/// Largest number of raw bytes in one row.
pub const PART_CHUNK: usize = 512 * 1024;
/// Version of the row format, stored in the `__manifest` row.
pub const SCHEMA_VERSION: u64 = 1;
/// Cap on the decoded size of one part.
pub const MAX_PART_BYTES: usize = 16 * 1024 * 1024;
/// Cap on the decoded size of all parts together.
pub const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
/// Cap on the rows of `__export_cells`.
pub const MAX_CELLS: usize = 100_000;
/// Cap on the part rows (chunks included) of `__export_template`.
pub const MAX_PART_ROWS: usize = 1_000;
const SCRUB_PATH: &str = "__scrub";
const MANIFEST_PATH: &str = "__manifest";

/// The stored rows are not a template.
#[derive(Debug, thiserror::Error)]
#[error("export tables: {0}")]
pub struct TableError(String);

fn bad<T>(why: impl Into<String>) -> Result<T, TableError> {
    Err(TableError(why.into()))
}

/// The rows of `__export_template` and `__export_cells`.
///
/// The cells table is never empty for a real template (the three sheets have
/// hundreds of cells), which matters because Postgres stores no rows for an
/// empty table: an empty `__export_cells` would read back as "table absent".
/// [`from_rows`] therefore rejects a template without cells. These functions
/// are plain codec helpers, not a stable public API beyond the two crates
/// that use them.
#[must_use]
pub fn to_rows(t: &ExportTemplate) -> (Vec<Value>, Vec<Value>) {
    let mut template = Vec::new();
    for (path, bytes) in &t.parts {
        if bytes.len() <= PART_CHUNK {
            template.push(json!({ "path": path, "b64": STANDARD.encode(bytes) }));
        } else {
            for (n, chunk) in bytes.chunks(PART_CHUNK).enumerate() {
                template.push(json!({ "path": path, "part": n, "b64": STANDARD.encode(chunk) }));
            }
        }
    }
    template.push(json!({ "path": SCRUB_PATH, "json": t.scrub }));
    let sheets: Vec<Value> = t
        .manifest
        .sheets
        .iter()
        .map(|s| {
            let mut sheet = json!({ "name": s.name, "part_path": s.part_path });
            if !s.deleted_rows.is_empty() {
                sheet["deleted_rows"] = json!(&*s.deleted_rows);
            }
            sheet
        })
        .collect();
    template
        .push(json!({ "path": MANIFEST_PATH, "schema_version": SCHEMA_VERSION, "sheets": sheets }));

    let mut cells = Vec::new();
    for s in &t.manifest.sheets {
        for c in &s.cells {
            let mut row = Map::new();
            row.insert("sheet".to_owned(), json!(s.name));
            row.insert("addr".to_owned(), json!(c.addr));
            row.insert("class".to_owned(), json!(c.class));
            if let Some(f) = &c.formula {
                row.insert("formula".to_owned(), json!(f));
            }
            row.insert("type".to_owned(), json!(c.value_type));
            row.insert("has_cached_value".to_owned(), json!(c.has_cached_value));
            row.insert("blanked".to_owned(), json!(c.blanked));
            cells.push(Value::Object(row));
        }
    }
    (template, cells)
}

fn str_field<'a>(row: &'a Value, key: &str) -> Result<&'a str, TableError> {
    match row.get(key).and_then(Value::as_str) {
        Some(s) => Ok(s),
        None => bad(format!("row without a text field `{key}`")),
    }
}

fn bool_field(row: &Value, key: &str) -> Result<bool, TableError> {
    match row.get(key).and_then(Value::as_bool) {
        Some(b) => Ok(b),
        None => bad(format!("row without a boolean field `{key}`")),
    }
}

/// Rebuilds the template from the rows of both tables.
///
/// # Errors
/// [`TableError`] for a missing or duplicated row, an unknown format version,
/// a part that does not decode or exceeds a size cap, an unsafe part path, an
/// unknown class or type, a cell of an unlisted or duplicated place, a
/// formula that disagrees with the class, a manifest part that is not stored.
pub fn from_rows(template: &[Value], cells: &[Value]) -> Result<ExportTemplate, TableError> {
    if cells.is_empty() {
        return bad("no cells (the cells table is absent or empty)");
    }
    if cells.len() > MAX_CELLS {
        return bad(format!("more than {MAX_CELLS} cells"));
    }
    if template.len() > MAX_PART_ROWS + 2 {
        return bad(format!("more than {MAX_PART_ROWS} part rows"));
    }
    let mut rows = TemplateRows::default();
    for row in template {
        rows.read(row)?;
    }
    let (Some(scrub), Some(sheets)) = (rows.scrub, rows.sheets) else {
        return bad("scrub or manifest row is missing");
    };
    let parts = decode_parts(&rows.chunks)?;
    let manifest = build_manifest(sheets, cells, &parts)?;
    Ok(ExportTemplate {
        parts,
        manifest,
        scrub,
    })
}

/// What the rows of `__export_template` add up to, before decoding.
#[derive(Default)]
struct TemplateRows<'a> {
    chunks: Chunks<'a>,
    scrub: Option<ScrubRules>,
    sheets: Option<&'a Vec<Value>>,
}

impl<'a> TemplateRows<'a> {
    fn read(&mut self, row: &'a Value) -> Result<(), TableError> {
        match str_field(row, "path")? {
            SCRUB_PATH => self.read_scrub(row),
            MANIFEST_PATH => self.read_manifest(row),
            path => self.read_part(path, row),
        }
    }

    fn read_scrub(&mut self, row: &Value) -> Result<(), TableError> {
        let json = row.get("json").cloned().unwrap_or(Value::Null);
        let rules: ScrubRules =
            serde_json::from_value(json).map_err(|e| TableError(format!("scrub rules: {e}")))?;
        if self.scrub.replace(rules).is_some() {
            return bad("two scrub rows");
        }
        Ok(())
    }

    fn read_manifest(&mut self, row: &'a Value) -> Result<(), TableError> {
        if row.get("schema_version").and_then(part_number) != Some(SCHEMA_VERSION) {
            return bad(format!(
                "unsupported export table version {:?}",
                row.get("schema_version")
            ));
        }
        let Some(list) = row.get("sheets").and_then(Value::as_array) else {
            return bad("manifest row without `sheets`");
        };
        if self.sheets.replace(list).is_some() {
            return bad("two manifest rows");
        }
        Ok(())
    }

    /// A package part, whole or one chunk of it.
    fn read_part(&mut self, path: &'a str, row: &'a Value) -> Result<(), TableError> {
        check_path(path)?;
        let part = match row.get("part") {
            None => None,
            Some(n) => match part_number(n) {
                Some(n) => Some(n),
                None => return bad(format!("{path}: part is not a number")),
            },
        };
        let b64 = str_field(row, "b64")?;
        if self
            .chunks
            .entry(path)
            .or_default()
            .insert(part, b64)
            .is_some()
        {
            return bad(format!("{path}: duplicate row"));
        }
        Ok(())
    }
}

fn build_manifest(
    sheets: &[Value],
    cells: &[Value],
    parts: &BTreeMap<String, Vec<u8>>,
) -> Result<Manifest, TableError> {
    let mut manifest = Manifest::default();
    for s in sheets {
        let (name, part_path) = sheet_ref(s, parts)?;
        if manifest.sheets.iter().any(|m| m.name == name) {
            return bad(format!("duplicate sheet {name}"));
        }
        manifest.sheets.push(ManifestSheet {
            name: name.to_owned(),
            part_path: part_path.to_owned(),
            cells: Vec::new(),
            deleted_rows: deleted_rows(s)?,
        });
    }
    add_cells(&mut manifest, cells)?;
    Ok(manifest)
}

/// Name and part path of a `__manifest` sheet entry; its part must be stored.
fn sheet_ref<'a>(
    s: &'a Value,
    parts: &BTreeMap<String, Vec<u8>>,
) -> Result<(&'a str, &'a str), TableError> {
    let name = str_field(s, "name")?;
    let part_path = str_field(s, "part_path")?;
    check_path(part_path)?;
    if !parts.contains_key(part_path) {
        return bad(format!("{name}: part {part_path} is not stored"));
    }
    Ok((name, part_path))
}

/// Files every `__export_cells` row under its sheet; no cell appears twice.
fn add_cells(manifest: &mut Manifest, cells: &[Value]) -> Result<(), TableError> {
    let mut seen: HashSet<(&str, &str)> = HashSet::new();
    for row in cells {
        let sheet = str_field(row, "sheet")?;
        let Some(target) = manifest.sheets.iter_mut().find(|s| s.name == sheet) else {
            return bad(format!("cell of unlisted sheet {sheet}"));
        };
        let cell = cell_of(row)?;
        if !seen.insert((sheet, str_field(row, "addr")?)) {
            return bad(format!("duplicate cell {sheet}!{}", cell.addr));
        }
        target.cells.push(cell);
    }
    Ok(())
}

/// `deleted_rows` of a manifest sheet: ascending, absent when none.
fn deleted_rows(sheet: &Value) -> Result<DeletedRows, TableError> {
    let Some(list) = sheet.get("deleted_rows") else {
        return Ok(DeletedRows::default());
    };
    list.as_array()
        .and_then(|a| {
            a.iter()
                .map(|n| part_number(n).and_then(|n| u32::try_from(n).ok()))
                .collect::<Option<Vec<u32>>>()
        })
        .and_then(|rows| DeletedRows::new(rows).ok())
        .map_or_else(|| bad("deleted_rows is not an ascending list of rows"), Ok)
}

/// The `formula` field: absent or null for a constant, otherwise text.
fn formula_of(row: &Value) -> Result<Option<String>, TableError> {
    match row.get("formula") {
        None | Some(Value::Null) => Ok(None),
        Some(f) => f
            .as_str()
            .map(|f| Some(f.to_owned()))
            .ok_or_else(|| TableError("formula is not text".to_owned())),
    }
}

/// Reads a stored name (`what` is for the message) as its enum.
fn enum_of<T: serde::de::DeserializeOwned>(name: &str, what: &str) -> Result<T, TableError> {
    serde_json::from_value(json!(name)).map_err(|_| TableError(format!("unknown {what} {name}")))
}

/// Class and formula of a cell row; a constant has no formula, any other class has one.
fn class_and_formula(row: &Value, addr: &str) -> Result<(CellClass, Option<String>), TableError> {
    let class: CellClass = enum_of(str_field(row, "class")?, "class")?;
    let formula = formula_of(row)?;
    // The importer writes a formula text for every formula cell (external
    // ones included) and none for a constant.
    if (class == CellClass::Constant) != formula.is_none() {
        return bad(format!("{addr}: formula does not fit class {class:?}"));
    }
    Ok((class, formula))
}

fn cell_of(row: &Value) -> Result<ManifestCell, TableError> {
    let addr = str_field(row, "addr")?;
    let (class, formula) = class_and_formula(row, addr)?;
    Ok(ManifestCell {
        addr: addr.to_owned(),
        class,
        formula,
        value_type: enum_of(str_field(row, "type")?, "type")?,
        has_cached_value: bool_field(row, "has_cached_value")?,
        blanked: bool_field(row, "blanked")?,
    })
}
