#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting, clippy::too_many_lines)] // why: test code

//! Untrusted workbook data is checked where it enters: cell addresses, styles,
//! helper formula cells without text.

mod support;

use catalog_import::export_template::build_export_template;
use catalog_import::model::{self, MODEL_SHEETS};
use catalog_import::report::Report;
use catalog_import::xlsx::{self, XlsxError};
use serde_json::json;
use support::{Book, sheet_xml};

fn read(rows: &str) -> Result<(), XlsxError> {
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet("S", sheet_xml(rows, ""))
        .write(dir.path());
    let wb = xlsx::open(&path)?;
    for row in wb.sheet_rows("S")? {
        row?;
    }
    Ok(())
}

#[test]
fn cell_without_address_is_an_error() {
    let err = read(r#"<row r="1"><c><v>1</v></c></row>"#).unwrap_err();
    assert!(matches!(err, XlsxError::BadCellRef(r) if r.is_empty()));
}

#[test]
fn cell_with_a_bad_address_is_an_error() {
    for bad in ["1A", "A0", "XFE1", "A-1"] {
        let err = read(&format!(r#"<row r="1"><c r="{bad}"><v>1</v></c></row>"#)).unwrap_err();
        assert!(
            matches!(&err, XlsxError::BadCellRef(r) if r == bad),
            "{err}"
        );
    }
}

#[test]
fn cell_with_a_bad_style_index_is_an_error() {
    let err = read(r#"<row r="1"><c r="A1" s="x"><v>1</v></c></row>"#).unwrap_err();
    assert!(matches!(err, XlsxError::BadCellStyle { cell, .. } if cell == "A1"));
}

#[test]
fn malformed_xml_error_names_the_byte_position() {
    let err = read(r#"<row r="1"><c r="A1"><v>1</v></row>"#).unwrap_err();
    assert!(
        matches!(&err, XlsxError::Xml(m) if m.contains("at byte ")),
        "{err}"
    );
}

#[test]
fn template_rewriter_rejects_a_cell_without_address() {
    let dir = tempfile::tempdir().unwrap();
    let kept = ["0. Инструкция", "1. Паспорт", "2. Модель"];
    let path = Book::new()
        .sheet(
            "1. Паспорт",
            sheet_xml(r"<row r='1'><c><v>1</v></c></row>", ""),
        )
        .pad_model_sheets()
        .write(dir.path());
    let err = build_export_template(&path, &kept).unwrap_err().to_string();
    assert!(err.contains("cell reference"), "{err}");
}

#[test]
fn helper_formula_cell_without_text_and_value_does_not_kill_the_import() {
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet(
            "2. Модель",
            sheet_xml(
                r#"<row r="1"><c r="A1"><f/></c><c r="B1"><f></f></c><c r="C1"><v>2</v></c></row>"#,
                "",
            ),
        )
        .pad_model_sheets()
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    let mut report = Report::default();
    let t = model::extract(&wb, &mut report).unwrap();
    assert_eq!(
        t["2. Модель"][0],
        json!({"_row": 1, "A": {"e": "#N/A"}, "B": {"e": "#N/A"}, "C": 2})
    );
    assert_eq!(t.len(), MODEL_SHEETS.len());
}

#[test]
fn flipped_byte_in_a_sheet_part_fails_the_crc_check() {
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .stored()
        .sheet(
            "S",
            sheet_xml(r#"<row r="1"><c r="A1"><v>1111</v></c></row>"#, ""),
        )
        .write(dir.path());
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes.windows(10).position(|w| w == b"<v>1111</v").unwrap();
    bytes[at + 3] = b'2';
    std::fs::write(&path, bytes).unwrap();
    let wb = xlsx::open(&path).unwrap();
    let err = wb.sheet_rows("S").unwrap().find_map(Result::err).unwrap();
    assert!(err.to_string().contains("checksum"), "{err}");
}

#[test]
fn sheet_part_cut_before_the_end_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let cut = concat!(
        r#"<?xml version="1.0"?><worksheet xmlns="x"><sheetData><row r="1"><c r="A1"><v>1</v>"#,
        r#"</c></row><row r="2"><c r="A2"><v>2</v>"#,
    );
    let path = Book::new().sheet("S", cut.to_owned()).write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    let err = wb.sheet_rows("S").unwrap().find_map(Result::err).unwrap();
    assert!(err.to_string().contains("</worksheet>"), "{err}");
    assert!(wb.merged_ranges("S").is_err());
    assert!(wb.list_validations("S").is_err());
}
