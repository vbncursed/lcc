//! The output package: template parts with the rewritten sheets, zipped
//! deterministically.

use std::collections::BTreeMap;
use std::io::Write;

use export_model::ExportTemplate;
use zip::{CompressionMethod, DateTime, ZipWriter, write::SimpleFileOptions};

const FIRST: [&str; 2] = ["[Content_Types].xml", "_rels/.rels"];

/// Writes the template parts, `replaced` taking precedence, as a zip with
/// fixed timestamps and permissions: `[Content_Types].xml` and the root
/// relationships first, the rest in path order. Same inputs, same bytes.
pub(super) fn assemble(
    template: &ExportTemplate,
    replaced: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let parts = merged_parts(template, replaced);
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644);
    let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut put = |name: &str, body: &[u8]| -> Result<(), String> {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(body).map_err(|e| e.to_string())
    };
    for name in FIRST {
        if let Some(body) = parts.get(name) {
            put(name, body)?;
        }
    }
    for (name, body) in &parts {
        if !FIRST.contains(name) {
            put(name, body)?;
        }
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// The template parts with `replaced` laid over them.
fn merged_parts<'a>(
    template: &'a ExportTemplate,
    replaced: &'a BTreeMap<String, Vec<u8>>,
) -> BTreeMap<&'a str, &'a [u8]> {
    let mut parts: BTreeMap<&str, &[u8]> = template
        .parts
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    parts.extend(replaced.iter().map(|(k, v)| (k.as_str(), v.as_slice())));
    parts
}
