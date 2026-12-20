//! A small export template on top of the mini model: three sheets with
//! constants, live formulas (class A), derived cells (B), a blanked cell and
//! an input/override/series cell set, in hand-written sheet XML.
#![allow(dead_code, clippy::unwrap_used)]

use std::collections::BTreeMap;

use calc::model::CalcModel;
use export_model::{
    CellClass, ExportTemplate, Manifest, ManifestCell, ManifestSheet, ScrubRules, ValueType,
    tables::to_rows,
};
use serde_json::Value;

use super::{MAIN, f, mini_tables_with, sheet};

pub const INSTR: &str = "0. Инструкция";
pub const PASS: &str = "1. Паспорт";
pub const REMOVED: &str = "Данные";

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// One template cell: its `<c>` XML, and the manifest entry.
struct Cell {
    xml: &'static str,
    class: CellClass,
    formula: Option<&'static str>,
    kind: ValueType,
    cached: bool,
    blanked: bool,
}

fn addr_of(xml: &str) -> &str {
    let at = xml.find("r=\"").unwrap() + 3;
    &xml[at..at + xml[at..].find('"').unwrap()]
}

fn constant(xml: &'static str, kind: ValueType) -> Cell {
    Cell {
        xml,
        class: CellClass::Constant,
        formula: None,
        kind,
        cached: true,
        blanked: false,
    }
}

fn live(xml: &'static str, formula: &'static str, kind: ValueType) -> Cell {
    Cell {
        xml,
        class: CellClass::FormulaSelfContained,
        formula: Some(formula),
        kind,
        cached: true,
        blanked: false,
    }
}

fn derived(xml: &'static str, formula: &'static str, kind: ValueType, cached: bool) -> Cell {
    Cell {
        xml,
        class: CellClass::FormulaDerived,
        formula: Some(formula),
        kind,
        cached,
        blanked: false,
    }
}

fn row_of(addr: &str) -> u32 {
    addr.trim_start_matches(|c: char| c.is_ascii_alphabetic())
        .parse()
        .unwrap()
}

fn sheet_part(cells: &[Cell]) -> Vec<u8> {
    let mut rows = String::new();
    let mut current = 0;
    for c in cells {
        let row = row_of(addr_of(c.xml));
        if row != current {
            if current != 0 {
                rows.push_str("</row>");
            }
            rows.push_str("<row r=\"");
            rows.push_str(&row.to_string());
            rows.push_str("\">");
            current = row;
        }
        rows.push_str(c.xml);
    }
    rows.push_str("</row>");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"{NS}\">\
         <sheetData>{rows}</sheetData></worksheet>"
    )
    .into_bytes()
}

fn manifest_sheet(name: &str, part: &str, cells: &[Cell]) -> ManifestSheet {
    ManifestSheet {
        name: name.to_owned(),
        part_path: part.to_owned(),
        deleted_rows: export_model::DeletedRows::default(),
        cells: cells
            .iter()
            .filter(|c| !c.xml.contains("r=\"D37\""))
            .map(|c| ManifestCell {
                addr: addr_of(c.xml).to_owned(),
                class: c.class,
                formula: c.formula.map(str::to_owned),
                value_type: c.kind,
                has_cached_value: c.cached,
                blanked: c.blanked,
            })
            .collect(),
    }
}

fn instruction() -> Vec<Cell> {
    use ValueType::{Bool, Number, Text};
    vec![
        constant(r#"<c r="A1" s="1" t="s"><v>0</v></c>"#, Text),
        derived(
            r#"<c r="A2" s="2"><v>99</v></c>"#,
            "Данные!A1",
            Number,
            true,
        ),
        derived(
            r#"<c r="A3" s="2" t="inlineStr"><is><t>old</t></is></c>"#,
            r#"IF(Данные!A1>0,"да","нет")"#,
            Text,
            true,
        ),
        derived(r#"<c r="A4" t="b"><v>0</v></c>"#, "Данные!A1>0", Bool, true),
        Cell {
            blanked: true,
            ..derived(r#"<c r="A5" s="3"/>"#, "1/0", Number, false)
        },
        derived(
            r#"<c r="A6" t="inlineStr"><is><t>x</t></is></c>"#,
            r#""go http://srv.local/a"&"x""#,
            Text,
            true,
        ),
        derived(
            r#"<c r="A7" s="2"/>"#,
            r#"IF(Данные!A1>0,"","z")"#,
            Text,
            false,
        ),
    ]
}

fn passport() -> Vec<Cell> {
    use ValueType::Number;
    vec![
        constant(r#"<c r="A1"><v>5</v></c>"#, Number),
        live(
            r#"<c r="B1"><f>'2. Модель'!C25*2</f><v>1</v></c>"#,
            "'2. Модель'!C25*2",
            Number,
        ),
    ]
}

fn model_cells() -> Vec<Cell> {
    use ValueType::{Number, Text};
    let mut cells = vec![
        live(
            r#"<c r="C17" t="str"><f>C26&amp;"!"</f><v>old</v></c>"#,
            r#"C26&"!""#,
            Text,
        ),
        constant(r#"<c r="C25" s="4"><v>10</v></c>"#, Number),
        constant(
            r#"<c r="C26" s="4" t="inlineStr"><is><t>Север</t></is></c>"#,
            Text,
        ),
        live(r#"<c r="C37"><f>C25*2</f><v>1</v></c>"#, "C25*2", Number),
        constant(r#"<c r="D37" s="5"/>"#, Number),
        live(
            r#"<c r="E37"><f>IF(D37="",C37,D37)</f><v>1</v></c>"#,
            r#"IF(D37="",C37,D37)"#,
            Number,
        ),
        derived(r#"<c r="H5"><v>1</v></c>"#, "Данные!A1+E37", Number, true),
        live(r#"<c r="I5"><f>H5/2</f><v>1</v></c>"#, "H5/2", Number),
        live(r#"<c r="H6"><f>E37</f><v>1</v></c>"#, "E37", Number),
        live(
            r#"<c r="H11"><f>SUM(C51:L51)</f><v>1</v></c>"#,
            "SUM(C51:L51)",
            Number,
        ),
        live(
            r#"<c r="K11"><f>0.5+0.25</f><v>1</v></c>"#,
            "0.5+0.25",
            Number,
        ),
    ];
    // Row 17 comes before 25 in the document; keep rows ascending.
    cells.sort_by_key(|c| row_of(addr_of(c.xml)));
    cells
}

/// Series cells C50:L50 (inputs) and C51:L51 (live formulas), as XML strings.
fn series_cells() -> Vec<Cell> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut out = Vec::new();
    for (i, col) in "CDEFGHIJKL".chars().enumerate() {
        out.push(constant(
            leak(format!(r#"<c r="{col}50"><v>{}</v></c>"#, i + 1)),
            ValueType::Number,
        ));
    }
    for col in "CDEFGHIJKL".chars() {
        out.push(live(
            leak(format!(r#"<c r="{col}51"><f>{col}50*1</f><v>0</v></c>"#)),
            leak(format!("{col}50*1")),
            ValueType::Number,
        ));
    }
    out
}

fn main_sheet_cells() -> Vec<Cell> {
    let mut cells = model_cells();
    cells.extend(series_cells());
    cells.sort_by_key(|c| row_of(addr_of(c.xml)));
    cells
}

/// The hand-built template; `workbook.xml` lists exactly the three sheets.
pub fn template() -> ExportTemplate {
    let (i, p, m) = (instruction(), passport(), main_sheet_cells());
    let parts: BTreeMap<String, Vec<u8>> = BTreeMap::from([
        (
            "[Content_Types].xml".to_owned(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types \
            xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
                 <Default Extension=\"rels\" \
                 ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
                 <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
                 <Override PartName=\"/xl/workbook.xml\" \
                 ContentType=\"application/vnd.openxmlformats-officedocument.\
                 spreadsheetml.sheet.main+xml\"/>\
                 </Types>"
                .as_bytes()
                .to_vec(),
        ),
        (
            "_rels/.rels".to_owned(),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"{PKG_REL}\">\
                 <Relationship Id=\"rId1\" Type=\"{RNS}/officeDocument\" \
                 Target=\"xl/workbook.xml\"/></Relationships>"
            )
            .into_bytes(),
        ),
        (
            "xl/workbook.xml".to_owned(),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<workbook xmlns=\"{NS}\" \
                xmlns:r=\"{RNS}\"><sheets>\
                 <sheet name=\"{INSTR}\" sheetId=\"1\" r:id=\"rId1\"/>\
                 <sheet name=\"{PASS}\" sheetId=\"2\" r:id=\"rId2\"/>\
                 <sheet name=\"{MAIN}\" sheetId=\"4\" r:id=\"rId3\"/></sheets></workbook>"
            )
            .into_bytes(),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_owned(),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"{PKG_REL}\">\
                 <Relationship Id=\"rId1\" Type=\"{RNS}/worksheet\" \
                 Target=\"worksheets/sheet1.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"{RNS}/worksheet\" \
                 Target=\"worksheets/sheet2.xml\"/>\
                 <Relationship Id=\"rId3\" Type=\"{RNS}/worksheet\" \
                 Target=\"worksheets/sheet4.xml\"/>\
                 </Relationships>"
            )
            .into_bytes(),
        ),
        (
            "xl/styles.xml".to_owned(),
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<styleSheet xmlns=\"{NS}\"/>")
                .into_bytes(),
        ),
        (
            "xl/sharedStrings.xml".to_owned(),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<sst xmlns=\"{NS}\" count=\"1\" \
                uniqueCount=\"1\"><si><t>Инструкция</t></si></sst>"
            )
            .into_bytes(),
        ),
        ("xl/worksheets/sheet1.xml".to_owned(), sheet_part(&i)),
        ("xl/worksheets/sheet2.xml".to_owned(), sheet_part(&p)),
        ("xl/worksheets/sheet4.xml".to_owned(), sheet_part(&m)),
    ]);
    ExportTemplate {
        parts,
        manifest: Manifest {
            sheets: vec![
                manifest_sheet(INSTR, "xl/worksheets/sheet1.xml", &i),
                manifest_sheet(PASS, "xl/worksheets/sheet2.xml", &p),
                manifest_sheet(MAIN, "xl/worksheets/sheet4.xml", &m),
            ],
        },
        scrub: ScrubRules::new(vec![REMOVED.to_owned()]),
    }
}

/// Mini model tables plus the two kept sheets, the export tables and the
/// formulas behind the template. `data_a1` is the formula of the removed
/// helper sheet's cell that the derived cells read.
pub fn tables_with(data_a1: &str) -> BTreeMap<String, Vec<Value>> {
    let mut tables = mini_tables_with("Данные!A1+E37");
    tables.insert(REMOVED.to_owned(), sheet(&[("A1", f(data_a1))]));
    tables.insert(
        INSTR.to_owned(),
        sheet(&[
            ("A1", Value::from("Инструкция")),
            ("A2", f("Данные!A1")),
            ("A3", f(r#"IF(Данные!A1>0,"да","нет")"#)),
            ("A4", f("Данные!A1>0")),
            ("A5", f("1/0")),
            ("A6", f(r#""go http://srv.local/a"&"x""#)),
            ("A7", f(r#"IF(Данные!A1>0,"","z")"#)),
        ]),
    );
    tables.insert(
        PASS.to_owned(),
        sheet(&[("A1", Value::from(5)), ("B1", f("'2. Модель'!C25*2"))]),
    );
    let (parts, cells) = to_rows(&template());
    tables.insert("__export_template".to_owned(), parts);
    tables.insert("__export_cells".to_owned(), cells);
    tables
}

pub fn tables() -> BTreeMap<String, Vec<Value>> {
    tables_with("'2. Модель'!C25*3")
}

pub fn model() -> CalcModel {
    CalcModel::from_tables(&tables()).unwrap()
}

/// Tables for `template` with the same model sheets as [`tables`].
pub fn tables_for(template: &ExportTemplate) -> BTreeMap<String, Vec<Value>> {
    let mut t = tables();
    let (parts, cells) = to_rows(template);
    t.insert("__export_template".to_owned(), parts);
    t.insert("__export_cells".to_owned(), cells);
    t
}

/// A model whose template has `from` replaced by `to` in the sheet part.
pub fn model_with_patched_part(part: &str, from: &str, to: &str) -> CalcModel {
    let mut t = template();
    let xml = String::from_utf8(t.parts[part].clone()).unwrap();
    assert!(xml.contains(from), "{from} not in {part}");
    t.parts
        .insert(part.to_owned(), xml.replace(from, to).into_bytes());
    CalcModel::from_tables(&tables_for(&t)).unwrap()
}

/// A zip archive holding one entry.
pub fn zip_with(name: &str, data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file(name, zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(data).unwrap();
    zip.finish().unwrap().into_inner()
}
