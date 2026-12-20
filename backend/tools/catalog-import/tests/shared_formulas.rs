#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting, clippy::too_many_lines)] // why: test code

mod support;

use catalog_import::model;
use catalog_import::report::Report;
use catalog_import::xlsx;
use support::{Book, sheet_xml};

const SHEET: &str = "2. Модель";

fn padded(rows: &str) -> Book {
    Book::new()
        .sheet(SHEET, sheet_xml(rows, ""))
        .pad_model_sheets()
}

fn formulas(rows: &str) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet(SHEET, sheet_xml(rows, ""))
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    let mut t = model::extract_sheets(&wb, &mut Report::default(), &[SHEET]).unwrap();
    let mut out = Vec::new();
    for row in t.remove(SHEET).unwrap() {
        for (col, cell) in row.as_object().unwrap() {
            if let Some(f) = cell.get("f") {
                out.push((
                    format!("{col}{}", row["_row"]),
                    f.as_str().unwrap().to_owned(),
                ));
            }
        }
    }
    out
}

fn text(v: &[(String, String)], at: &str) -> String {
    v.iter().find(|(a, _)| a == at).unwrap().1.clone()
}

#[test]
fn shared_formula_children_are_translated_from_master() {
    let f = formulas(
        r#"<row r="1"><c r="C1"><f t="shared" ref="C1:C3" si="0">A1*B$1</f><v>1</v></c></row>
<row r="2"><c r="C2"><f t="shared" si="0"/><v>2</v></c></row>
<row r="3"><c r="C3"><f t="shared" si="0"/><v>3</v></c></row>"#,
    );
    assert_eq!(text(&f, "C1"), "A1*B$1");
    assert_eq!(text(&f, "C2"), "A2*B$1");
    assert_eq!(text(&f, "C3"), "A3*B$1");
}

#[test]
fn shared_formula_two_dimensional_group_and_interleaved_groups() {
    let f = formulas(concat!(
        r#"<row r="1"><c r="E1"><f t="shared" ref="E1:F2" si="7">A1+$B1</f><v>1</v></c>"#,
        r#"<c r="F1"><f t="shared" si="7"/><v>1</v></c><c r="H1"><f t="shared" "#,
        r#"ref="H1:H2" si="8">C$1</f><v>1</v></c></row>"#,
        "\n",
        r#"<row r="2"><c r="E2"><f t="shared" si="7"/><v>1</v></c><c r="F2"><f "#,
        r#"t="shared" si="7"/><v>1</v></c><c r="H2"><f t="shared" si="8"/><v>1</v></c>"#,
        r#"</row>"#,
    ));
    assert_eq!(text(&f, "F1"), "B1+$B1");
    assert_eq!(text(&f, "E2"), "A2+$B2");
    assert_eq!(text(&f, "F2"), "B2+$B2");
    assert_eq!(text(&f, "H2"), "C$1");
}

#[test]
fn shared_child_without_master_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let rows = r#"<row r="2"><c r="C2"><f t="shared" si="0"/><v>2</v></c></row>"#;
    let path = Book::new()
        .sheet(SHEET, sheet_xml(rows, ""))
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    let err = model::extract_sheets(&wb, &mut Report::default(), &[SHEET]).unwrap_err();
    assert!(err.to_string().contains("C2"), "{err}");
}

#[test]
fn shared_child_outside_group_range_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let rows = r#"<row r="1"><c r="C1"><f t="shared" ref="C1:C2" si="0">A1</f><v>1</v></c></row>
<row r="3"><c r="C3"><f t="shared" si="0"/><v>2</v></c></row>"#;
    let wb = xlsx::open(&padded(rows).write(dir.path())).unwrap();
    match model::extract(&wb, &mut Report::default()).unwrap_err() {
        model::ModelError::SharedChildOutsideRange { sheet, cell } => {
            assert_eq!((sheet.as_str(), cell.as_str()), (SHEET, "C3"));
        }
        other => panic!("{other:?}"),
    }
}
