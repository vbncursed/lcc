//! Mini `.xlsx` builder shared by the integration tests.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::format_collect,
    clippy::format_push_string,
    clippy::excessive_nesting // why: test code
)]

use std::io::Write;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;

pub const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// Wraps `<row>` markup and an optional tail (validations, `extLst`) into a worksheet.
pub fn sheet_xml(rows: &str, tail: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><worksheet xmlns=\"{NS}\"><sheetData>{rows}</sheetData>\
            {tail}</worksheet>"
    )
}

/// `styles.xml` with the given solid-fill colours (fill 0 and 1 are the
/// mandatory `none`/`gray125` ones) and one `xf` per entry of `xf_fills`.
pub fn styles_xml(solid_fills: &[&str], xf_fills: &[usize]) -> String {
    let fills: String = solid_fills
        .iter()
        .map(|rgb| {
            format!(
                "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"{rgb}\"/><bgColor \
                    indexed=\"64\"/></patternFill></fill>"
            )
        })
        .collect();
    let xfs: String = xf_fills
        .iter()
        .map(|id| format!(r#"<xf numFmtId="0" fontId="0" fillId="{id}" borderId="0"/>"#))
        .collect();
    format!(
        "<?xml version=\"1.0\"?><styleSheet xmlns=\"{NS}\"><fills count=\"{}\"><fill>\
            <patternFill patternType=\"none\"/></fill><fill><patternFill \
            patternType=\"gray125\"/></fill>{fills}</fills><cellStyleXfs count=\"1\"><xf \
            numFmtId=\"0\" fillId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\">{xfs}</cellXfs>\
            </styleSheet>",
        solid_fills.len() + 2,
        xf_fills.len()
    )
}

/// Builder of a minimal workbook; sheets get `rId1..` in the order added.
#[derive(Default)]
pub struct Book {
    sheets: Vec<(String, String)>,
    shared: Option<String>,
    styles: Option<String>,
    defined_names: Vec<(String, String)>,
    local_names: Vec<(usize, String, String)>,
    external_links: Vec<String>,
    stored: bool,
}

impl Book {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sheet(mut self, name: &str, xml: String) -> Self {
        self.sheets.push((name.to_owned(), xml));
        self
    }

    pub fn shared_strings(mut self, xml: String) -> Self {
        self.shared = Some(xml);
        self
    }

    pub fn styles(mut self, xml: String) -> Self {
        self.styles = Some(xml);
        self
    }

    pub fn defined_name(mut self, name: &str, reference: &str) -> Self {
        self.defined_names
            .push((name.to_owned(), reference.to_owned()));
        self
    }

    /// Writes the zip parts uncompressed (so a test can flip a byte of one).
    pub fn stored(mut self) -> Self {
        self.stored = true;
        self
    }

    /// A name scoped to the sheet number `sheet` (0-based, `localSheetId`).
    pub fn local_defined_name(mut self, sheet: usize, name: &str, reference: &str) -> Self {
        self.local_names
            .push((sheet, name.to_owned(), reference.to_owned()));
        self
    }

    /// Adds an external workbook link part (`[1]`, `[2]`, ... in order added).
    pub fn external_link(mut self, xml: String) -> Self {
        self.external_links.push(xml);
        self
    }

    fn names_xml(&self) -> String {
        if self.defined_names.is_empty() && self.local_names.is_empty() {
            return String::new();
        }
        let inner: String = self
            .defined_names
            .iter()
            .map(|(n, r)| format!(r#"<definedName name="{n}">{r}</definedName>"#))
            .chain(self.local_names.iter().map(|(i, n, r)| {
                format!(r#"<definedName name="{n}" localSheetId="{i}">{r}</definedName>"#)
            }))
            .collect();
        format!("<definedNames>{inner}</definedNames>")
    }

    pub fn write(&self, dir: &Path) -> PathBuf {
        let sheets: String = self
            .sheets
            .iter()
            .enumerate()
            .map(|(i, (name, _))| {
                format!(
                    r#"<sheet name="{name}" sheetId="{0}" r:id="rId{0}"/>"#,
                    i + 1
                )
            })
            .collect();
        let names = self.names_xml();
        let n = self.sheets.len();
        let externals = if self.external_links.is_empty() {
            String::new()
        } else {
            let inner: String = (1..=self.external_links.len())
                .map(|i| format!(r#"<externalReference r:id="rId{}"/>"#, n + 10 + i))
                .collect();
            format!("<externalReferences>{inner}</externalReferences>")
        };
        let workbook = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                <workbook xmlns=\"{NS}\" \
                xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationshi\
                ps\"><sheets>{sheets}</sheets>{externals}{names}</workbook>"
        );
        let mut rels: String = (1..=n)
            .map(|i| {
                format!(
                    "<Relationship Id=\"rId{i}\" Type=\"x/worksheet\" \
                        Target=\"worksheets/sheet{i}.xml\"/>"
                )
            })
            .collect();
        if self.shared.is_some() {
            rels.push_str(&format!(
                r#"<Relationship Id="rId{}" Type="x/sharedStrings" Target="sharedStrings.xml"/>"#,
                n + 1
            ));
        }
        if self.styles.is_some() {
            rels.push_str(&format!(
                r#"<Relationship Id="rId{}" Type="x/styles" Target="styles.xml"/>"#,
                n + 2
            ));
        }
        for i in 1..=self.external_links.len() {
            rels.push_str(&format!(
                "<Relationship Id=\"rId{}\" Type=\"x/externalLink\" \
                    Target=\"externalLinks/externalLink{i}.xml\"/>",
                n + 10 + i
            ));
        }
        let rels = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                <Relationships \
                xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                {rels}</Relationships>"
        );

        self.write_package(dir, workbook, rels)
    }

    fn write_package(&self, dir: &Path, workbook: String, rels: String) -> PathBuf {
        let path = dir.join("mini.xlsx");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opts = if self.stored {
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)
        } else {
            SimpleFileOptions::default()
        };
        let types = format!(
            concat!(
                r#"<?xml version="1.0"?><Types "#,
                r#"xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
                r#"<Default Extension="rels" "#,
                r#"ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
                r#"<Default Extension="xml" ContentType="application/xml"/><Override "#,
                r#"PartName="/xl/workbook.xml" "#,
                r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.s"#,
                r#"heet.main+xml"/>{}</Types>"#,
            ),
            (1..=self.sheets.len())
                .map(|i| format!(
                    "<Override PartName=\"/xl/worksheets/sheet{i}.xml\" \
                        ContentType=\"application/vnd.openxmlformats-officedocument.spreads\
                        heetml.worksheet+xml\"/>"
                ))
                .collect::<String>()
        );
        let mut parts = vec![
            ("[Content_Types].xml".to_owned(), types),
            ("xl/workbook.xml".to_owned(), workbook),
            ("xl/_rels/workbook.xml.rels".to_owned(), rels),
        ];
        parts.extend(
            self.shared
                .clone()
                .map(|s| ("xl/sharedStrings.xml".to_owned(), s)),
        );
        parts.extend(self.styles.clone().map(|s| ("xl/styles.xml".to_owned(), s)));
        for (i, xml) in self.external_links.iter().enumerate() {
            parts.push((
                format!("xl/externalLinks/externalLink{}.xml", i + 1),
                xml.clone(),
            ));
        }
        for (i, (_, xml)) in self.sheets.iter().enumerate() {
            parts.push((format!("xl/worksheets/sheet{}.xml", i + 1), xml.clone()));
        }
        for (name, body) in parts {
            zip.start_file(name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }
}

use catalog_import::model::MODEL_SHEETS;

impl Book {
    /// Adds an empty sheet for every required model sheet not yet present.
    pub fn pad_model_sheets(mut self) -> Self {
        for name in MODEL_SHEETS {
            if !self.sheets.iter().any(|(n, _)| n == name) {
                // The instruction sheet lists the other sheets in A21:B30; the
                // export template insists on finding one of them there.
                let rows = if name == "0. Инструкция" {
                    concat!(
                        r#"<row r="21"><c r="A21" t="inlineStr"><is><t>2. Модель</t></is></c>"#,
                        r#"<c r="B21" t="inlineStr"><is><t>Нормативы</t></is></c></row>"#,
                    )
                } else {
                    ""
                };
                self.sheets.push((name.to_owned(), sheet_xml(rows, "")));
            }
        }
        self
    }
}

/// An inline-string cell `r` with style `s`.
pub fn txt(r: &str, s: u32, v: &str) -> String {
    format!(r#"<c r="{r}" s="{s}" t="inlineStr"><is><t>{v}</t></is></c>"#)
}

/// A numeric cell `r` with style `s`.
pub fn num(r: &str, s: u32, v: &str) -> String {
    format!(r#"<c r="{r}" s="{s}"><v>{v}</v></c>"#)
}

/// Row `n` holding `cells`.
pub fn row(n: u32, cells: &[String]) -> String {
    format!(r#"<row r="{n}">{}</row>"#, cells.concat())
}
