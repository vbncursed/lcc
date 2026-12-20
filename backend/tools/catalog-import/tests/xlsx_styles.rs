#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting, clippy::too_many_lines)] // why: test code

mod support;

use std::path::Path;

use catalog_import::xlsx::{self, Cell, Workbook};
use support::{Book, sheet_xml, styles_xml};

fn cells(wb: &Workbook, sheet: &str) -> Vec<Cell> {
    wb.sheet_rows(sheet)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .into_iter()
        .flatten()
        .collect()
}

fn cell<'a>(all: &'a [Cell], r: &str) -> &'a Cell {
    all.iter().find(|c| c.reference() == r).unwrap()
}

fn styled_book(dir: &Path) -> std::path::PathBuf {
    let rows = concat!(
        "\n",
        r#"<row r="1"><c r="A1" s="1"><v>1</v></c><c r="B1" s="2"><v>2</v></c><c r="C1" "#,
        r#"s="0"><v>3</v></c><c r="D1"><v>4</v></c></row>"#,
        "\n",
        r#"<row r="2" hidden="1"><c r="A2"><v>5</v></c></row>"#,
        "\n",
        r#"<row r="3" hidden="0"><c r="A3"><v>6</v></c></row>"#,
    );
    Book::new()
        .sheet("Лист", sheet_xml(rows, ""))
        .styles(styles_xml(&["FFCCFFCC", "FFFFFFCC"], &[0, 2, 3]))
        .defined_name("Нефть", "#REF!")
        .defined_name("Нефть", "Нормативы!$D$45:$D$50")
        .defined_name("Газ", "Нормативы!$D$39:$D$44")
        .defined_name("Мёртвое", "#REF!")
        .write(dir)
}

#[test]
fn cell_fill_resolves_green_and_yellow() {
    let dir = tempfile::tempdir().unwrap();
    let wb = xlsx::open(&styled_book(dir.path())).unwrap();
    let all = cells(&wb, "Лист");
    assert_eq!(cell(&all, "A1").style, Some(1));
    assert_eq!(wb.fill_rgb(1).as_deref(), Some("FFCCFFCC"));
    assert_eq!(wb.fill_rgb(2).as_deref(), Some("FFFFFFCC"));
}

#[test]
fn cell_without_fill_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let wb = xlsx::open(&styled_book(dir.path())).unwrap();
    let all = cells(&wb, "Лист");
    assert_eq!(cell(&all, "C1").style, Some(0));
    assert_eq!(wb.fill_rgb(0), None);
    assert_eq!(cell(&all, "D1").style, None);
    assert_eq!(wb.fill_rgb(99), None);
}

#[test]
fn defined_names_are_resolved_and_ref_errors_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let wb = xlsx::open(&styled_book(dir.path())).unwrap();
    let names = wb.defined_names();
    assert_eq!(names.len(), 2);
    assert_eq!(names["Нефть"], "Нормативы!$D$45:$D$50");
    assert_eq!(names["Газ"], "Нормативы!$D$39:$D$44");
    assert!(!names.contains_key("Мёртвое"));
}

#[test]
fn hidden_rows_are_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let wb = xlsx::open(&styled_book(dir.path())).unwrap();
    let all = cells(&wb, "Лист");
    assert!(!cell(&all, "A1").row_hidden);
    assert!(cell(&all, "A2").row_hidden);
    assert!(!cell(&all, "A3").row_hidden);
}

#[test]
fn workbook_without_styles_part_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let rows = r#"<row r="1"><c r="A1" s="1"><v>1</v></c></row>"#;
    let path = Book::new()
        .sheet("Лист", sheet_xml(rows, ""))
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    assert_eq!(wb.fill_rgb(1), None);
    assert!(wb.defined_names().is_empty());
    assert_eq!(cells(&wb, "Лист").len(), 1);
}

#[test]
fn styled_rows_keep_empty_cells_with_a_style_only() {
    let dir = tempfile::tempdir().unwrap();
    let rows = concat!(
        r#"<row r="1"><c r="A1" s="1"/><c r="B1"/><c r="C1" s="2"></c><c r="D1"><v>4</v></c>"#,
        r#"</row>"#,
    );
    let path = Book::new()
        .sheet("Лист", sheet_xml(rows, ""))
        .styles(styles_xml(&["FFCCFFCC", "FFFFFFCC"], &[0, 2, 3]))
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    let plain = cells(&wb, "Лист");
    assert_eq!(plain.len(), 1);
    let styled: Vec<Cell> = wb
        .sheet_rows_styled("Лист")
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .into_iter()
        .flatten()
        .collect();
    let refs: Vec<_> = styled.iter().map(Cell::reference).collect();
    assert_eq!(refs, ["A1", "C1", "D1"]);
    assert_eq!(cell(&styled, "A1").value, "");
    assert_eq!(cell(&styled, "A1").style, Some(1));
}

#[test]
fn sheet_names_compare_case_insensitively() {
    let dir = tempfile::tempdir().unwrap();
    let wb = xlsx::open(&styled_book(dir.path())).unwrap();
    assert!(wb.has_sheet("лист") && wb.has_sheet("ЛИСТ"));
    assert_eq!(cells(&wb, "лист").len(), cells(&wb, "Лист").len());
}
