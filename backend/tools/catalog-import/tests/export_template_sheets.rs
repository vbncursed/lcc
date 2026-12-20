#![allow(clippy::unwrap_used, clippy::too_many_lines)] // why: test code

//! Classification of the eight calculation sheets on a mini workbook: a
//! formula stays live only if every sheet it reads is kept; a `#REF!` formula
//! whose cache is `#REF!` is exported empty and noted.

mod support;

use catalog_import::export_template::{
    CellClass, ExportTemplate, build_export_template_with_notes,
};
use support::{Book, sheet_xml};

const KEPT: [&str; 3] = ["2. Модель", "5.1 САРЕХ ПАТ", "8.1 СЖЦ ПАТ"];

fn build(model: &str, capex: &str, lcc: &str) -> (ExportTemplate, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet("2. Модель", sheet_xml(model, ""))
        .sheet("5.1 САРЕХ ПАТ", sheet_xml(capex, ""))
        .sheet("8.1 СЖЦ ПАТ", sheet_xml(lcc, ""))
        .sheet("3.1 Расчет САРЕХ ПАТ", sheet_xml("", ""))
        .write(dir.path());
    build_export_template_with_notes(&path, &KEPT).unwrap()
}

fn cell<'a>(
    t: &'a ExportTemplate,
    sheet: &str,
    addr: &str,
) -> &'a catalog_import::export_template::ManifestCell {
    let s = t.manifest.sheets.iter().find(|s| s.name == sheet).unwrap();
    s.cells.iter().find(|c| c.addr == addr).unwrap()
}

#[test]
fn formulas_on_new_sheets_are_live_only_when_every_precedent_is_kept() {
    let (t, _) = build(
        r#"<row r="1"><c r="A1"><f>'5.1 САРЕХ ПАТ'!A1*2</f><v>6</v></c></row>"#,
        r#"<row r="1"><c r="A1"><v>3</v></c></row>"#,
        concat!(
            r#"<row r="1"><c r="A1"><f>'5.1 САРЕХ ПАТ'!A1+1</f><v>4</v></c><c r="B1"><f>'3.1 "#,
            r#"Расчет САРЕХ ПАТ'!A1</f><v>9</v></c></row>"#,
        ),
    );
    assert_eq!(
        cell(&t, "8.1 СЖЦ ПАТ", "A1").class,
        CellClass::FormulaSelfContained
    );
    assert_ne!(
        cell(&t, "8.1 СЖЦ ПАТ", "B1").class,
        CellClass::FormulaSelfContained
    );
    assert_eq!(
        cell(&t, "2. Модель", "A1").class,
        CellClass::FormulaSelfContained
    );
}

#[test]
fn a_ref_formula_with_ref_cache_is_blanked_and_noted() {
    let (t, notes) = build(
        "",
        r#"<row r="1"><c r="A1"><v>3</v></c></row>"#,
        r#"<row r="40"><c r="BI40" s="0" t="e"><f>BF40-SUM(#REF!)</f><v>#REF!</v></c></row>"#,
    );
    let c = cell(&t, "8.1 СЖЦ ПАТ", "BI40");
    assert!(c.blanked && !c.has_cached_value, "{c:?}");
    assert!(
        notes
            .iter()
            .any(|n| n == "8.1 СЖЦ ПАТ BI40: в исходной книге #REF!, ячейка выгружается пустой"),
        "{notes:?}"
    );
}

#[test]
fn a_book_without_ref_cells_adds_no_note() {
    let (_, notes) = build("", r#"<row r="1"><c r="A1"><v>3</v></c></row>"#, "");
    assert!(notes.is_empty(), "{notes:?}");
}
