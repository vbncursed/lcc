//! The OPC package: reading parts of the source zip, relationships, content
//! types and a deterministic zip writer.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use super::ExportTemplateError;
use super::xml::{attr_value, attrs_of, esc, split};
use crate::xlsx::XlsxError;
use crate::xlsx::resolve_target as resolve;

pub(super) const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
pub(super) const CT_PATH: &str = "[Content_Types].xml";
pub(super) const XML_DECL: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

/// Read access to the parts of the source `.xlsx`.
pub(super) struct Package {
    archive: ZipArchive<BufReader<File>>,
    names: BTreeSet<String>,
}

impl Package {
    pub fn open(path: &Path) -> Result<Self, ExportTemplateError> {
        let archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
        let names = archive
            .file_names()
            .filter_map(Result::ok)
            .map(std::borrow::Cow::into_owned)
            .collect();
        Ok(Self { archive, names })
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub fn bytes(&mut self, name: &str) -> Result<Vec<u8>, ExportTemplateError> {
        let mut file = match self.archive.by_name(name) {
            Ok(f) => f,
            Err(zip::result::ZipError::FileNotFound) => {
                return Err(XlsxError::MissingPart(name.to_owned()).into());
            }
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        file.read_to_end(&mut out)?;
        Ok(out)
    }

    pub fn text(&mut self, name: &str) -> Result<String, ExportTemplateError> {
        String::from_utf8(self.bytes(name)?)
            .map_err(|_| XlsxError::Xml(format!("{name} is not UTF-8")).into())
    }
}

/// One `<Relationship>`.
#[derive(Debug, Clone)]
pub(super) struct Rel {
    pub id: String,
    pub ty: String,
    /// `Target` as written.
    pub target: String,
    /// Package path of an internal target.
    pub resolved: Option<String>,
}

impl Rel {
    pub fn is(&self, suffix: &str) -> bool {
        self.ty.ends_with(suffix)
    }
}

/// `xl/worksheets/sheet1.xml` -> `xl/worksheets/_rels/sheet1.xml.rels`.
pub(super) fn rels_path(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

/// Relationships of the part `base` from the text of its `.rels`.
pub(super) fn parse_rels(xml: &str, base: &str) -> Result<Vec<Rel>, ExportTemplateError> {
    let mut out = Vec::new();
    for c in split(xml)?.children {
        if c.local() != "Relationship" {
            continue;
        }
        let a = attrs_of(c.raw)?;
        let external = attr_value(&a, "TargetMode") == Some("External");
        let (Some(id), Some(ty), Some(target)) = (
            attr_value(&a, "Id"),
            attr_value(&a, "Type"),
            attr_value(&a, "Target"),
        ) else {
            continue;
        };
        out.push(Rel {
            id: id.to_owned(),
            ty: ty.to_owned(),
            target: target.to_owned(),
            resolved: (!external).then(|| resolve(base, target)),
        });
    }
    Ok(out)
}

pub(super) fn render_rels(rels: &[Rel]) -> String {
    let mut out = format!("{XML_DECL}\n<Relationships xmlns=\"{REL_NS}\">");
    for r in rels {
        out.push_str(&format!(
            "<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"/>",
            esc(&r.id),
            esc(&r.ty),
            esc(&r.target)
        ));
    }
    out.push_str("</Relationships>");
    out
}

/// `[Content_Types].xml` of the source: defaults by extension, overrides by part.
#[derive(Debug, Default)]
pub(super) struct ContentTypes {
    pub defaults: BTreeMap<String, String>,
    pub overrides: BTreeMap<String, String>,
}

impl ContentTypes {
    pub fn parse(xml: &str) -> Result<Self, ExportTemplateError> {
        let mut out = Self::default();
        for c in split(xml)?.children {
            let a = attrs_of(c.raw)?;
            let Some(ty) = attr_value(&a, "ContentType") else {
                continue;
            };
            match (
                c.local(),
                attr_value(&a, "Extension"),
                attr_value(&a, "PartName"),
            ) {
                ("Default", Some(ext), _) => {
                    out.defaults.insert(ext.to_ascii_lowercase(), ty.to_owned());
                }
                ("Override", _, Some(part)) => {
                    out.overrides.insert(part.to_owned(), ty.to_owned());
                }
                _ => {}
            }
        }
        Ok(out)
    }

    /// Content types for exactly the given parts: the defaults of the
    /// extensions they use and the overrides they had.
    pub fn render_for<'a>(&self, parts: impl Iterator<Item = &'a String>) -> String {
        let mut used_ext = BTreeSet::from(["rels".to_owned(), "xml".to_owned()]);
        let mut overrides = BTreeMap::new();
        for p in parts {
            if let Some((_, ext)) = p.rsplit_once('.') {
                used_ext.insert(ext.to_ascii_lowercase());
            }
            if let Some(t) = self.overrides.get(&format!("/{p}")) {
                overrides.insert(format!("/{p}"), t.clone());
            }
        }
        let mut out = format!(
            "{XML_DECL}\n<Types \
            xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">"
        );
        for ext in &used_ext {
            let fallback = match ext.as_str() {
                "rels" => Some("application/vnd.openxmlformats-package.relationships+xml"),
                "xml" => Some("application/xml"),
                _ => None,
            };
            if let Some(ty) = self.defaults.get(ext).map(String::as_str).or(fallback) {
                out.push_str(&format!(
                    "<Default Extension=\"{ext}\" ContentType=\"{}\"/>",
                    esc(ty)
                ));
            }
        }
        for (part, ty) in &overrides {
            out.push_str(&format!(
                "<Override PartName=\"{}\" ContentType=\"{}\"/>",
                esc(part),
                esc(ty)
            ));
        }
        out.push_str("</Types>");
        out
    }
}

/// Deterministic zip: fixed timestamps and permissions, `[Content_Types].xml`
/// and the root relationships first, the rest in path order.
pub(super) fn write_zip(parts: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, ExportTemplateError> {
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644);
    let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let first = [CT_PATH, "_rels/.rels"];
    for name in first {
        if let Some(body) = parts.get(name) {
            put(&mut zip, name, body, opts)?;
        }
    }
    for (name, body) in parts {
        if !first.contains(&name.as_str()) {
            put(&mut zip, name, body, opts)?;
        }
    }
    Ok(zip.finish()?.into_inner())
}

fn put(
    zip: &mut ZipWriter<std::io::Cursor<Vec<u8>>>,
    name: &str,
    body: &[u8],
    opts: SimpleFileOptions,
) -> Result<(), ExportTemplateError> {
    zip.start_file(name, opts)?;
    zip.write_all(body)?;
    Ok(())
}
