#![allow(clippy::unwrap_used)]
#![allow(
    clippy::cognitive_complexity,
    clippy::excessive_nesting,
    clippy::too_many_lines
)] // why: test code

//! The model sheet's leftover rows marked «Удалить» are cut out of the
//! export template, with every address and reference below them moved up.

mod support;

use catalog_import::export_template::{ExportTemplate, build_export_template_with_notes};
use support::{Book, sheet_xml};

const KEPT: [&str; 3] = ["0. Инструкция", "1. Паспорт", "2. Модель"];

fn text(r: u32, col: &str, s: &str) -> String {
    format!(r#"<c r="{col}{r}" t="inlineStr"><is><t xml:space="preserve">{s}</t></is></c>"#)
}

/// Row 3 of the model is the leftover: it holds the master of the shared
/// formula `C3:C5`, a merge, a validation and a conditional format.
fn build(extra_model_cell: &str) -> Result<ExportTemplate, String> {
    build_with(extra_model_cell, "")
}

/// [`build`] plus extra markup after the data validations (hyperlinks).
fn build_with(extra_model_cell: &str, extra_tail: &str) -> Result<ExportTemplate, String> {
    build_noted(extra_model_cell, extra_tail).map(|(t, _)| t)
}

/// [`build_with`] plus the notes for the import report.
fn build_noted(
    extra_model_cell: &str,
    extra_tail: &str,
) -> Result<(ExportTemplate, Vec<String>), String> {
    let model =
        {
            let rows = [
            format!(r#"<row r="1"><c r="A1"><v>5</v></c>{}</row>"#, text(1, "B", "Заголовок")),
            format!(
                concat!(
                        r#"<row r="2"><c r="A2"><v>6</v></c>{}<c r="C2"><f>SUM(A1:A5)</f><v>1</v>"#,
                        r#"</c><c r="E2"><f>A4*2</f><v>1</v></c></row>"#,
                    ),
                text(2, "B", "Метка 2")
            ),
            format!(
                "<row r=\"3\" ht=\"40\" customHeight=\"1\"><c r=\"A3\"><v>7</v></c>{}<c r=\"C3\">\
                    <f t=\"shared\" ref=\"C3:C5\" si=\"0\">$A$1*2</f><v>10</v></c>\
                    {extra_model_cell}</row>",
                text(3, "B", " Удалить ")
            ),
            format!(
                concat!(
                        r#"<row r="4"><c r="A4"><v>8</v></c>{}<c r="C4"><f t="shared" si="0"/><v>"#,
                        r#"10</v></c><c r="D4"><f>A2+A4</f><v>14</v></c></row>"#,
                    ),
                text(4, "B", "Метка 4")
            ),
            format!(
                concat!(
                        r#"<row r="5"><c r="A5"><v>9</v></c>{}<c r="C5"><f t="shared" si="0"/><v>"#,
                        r#"10</v></c><c r="D5"><f>SUM(A4:A5)</f><v>17</v></c></row>"#,
                    ),
                text(5, "B", "Метка 5")
            ),
        ]
        .concat();
            let tail = concat!(
                concat!(
                    r#"<mergeCells count="3"><mergeCell ref="A1:B1"/><mergeCell ref="A3:B3"/>"#,
                    r#"<mergeCell ref="D4:E5"/></mergeCells>"#,
                ),
                concat!(
                    r#"<conditionalFormatting sqref="B3"><cfRule type="expression" dxfId="0" "#,
                    r#"priority="1"><formula>$A$3&gt;0</formula></cfRule></conditionalFormatting>"#,
                ),
                concat!(
                    r#"<conditionalFormatting sqref="B5"><cfRule type="expression" dxfId="0" "#,
                    r#"priority="2"><formula>LEFT($A$5,1)="9"</formula></cfRule>"#,
                    r#"</conditionalFormatting>"#,
                ),
                r#"<dataValidations count="2">"#,
                concat!(
                    r#"<dataValidation type="list" sqref="L3"><formula1>$A$4:$A$5</formula1>"#,
                    r#"</dataValidation>"#,
                ),
                concat!(
                    r#"<dataValidation type="list" sqref="L5"><formula1>$A$4:$A$5</formula1>"#,
                    r#"</dataValidation>"#,
                ),
                r#"</dataValidations>"#,
            )
            .to_owned()
                + extra_tail;
            sheet_xml(&rows, &tail).replace("<sheetData>", r#"<dimension ref="A1:L5"/><sheetData>"#)
        };
    let passport = sheet_xml(
        concat!(
            r#"<row r="1"><c r="A1"><f>'2. Модель'!C4*2</f><v>20</v></c><c r="B1"><f>SUM('2. "#,
            r#"Модель'!A1:A5)</f><v>35</v></c></row>"#,
        ),
        "",
    );
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet(KEPT[1], passport)
        .sheet(KEPT[2], model)
        .sheet("Нормативы", sheet_xml("", ""))
        .pad_model_sheets()
        .write(dir.path());
    build_export_template_with_notes(&path, &KEPT).map_err(|e| e.to_string())
}

/// The XML of the kept sheet number `n` (0 instruction, 1 passport, 2 model).
fn part(t: &ExportTemplate, n: usize) -> String {
    String::from_utf8(t.parts[&t.manifest.sheets[n].part_path].clone()).unwrap()
}

#[test]
fn marked_row_is_cut_and_everything_below_moves_up() {
    let t = build("").unwrap();
    let model = part(&t, 2);
    assert!(!model.contains("Удалить"), "{model}");
    assert_eq!(model.matches("<row ").count(), 4);
    assert!(
        !model.contains(r#"r="5""#) && !model.contains("A5"),
        "{model}"
    );
    assert!(model.contains(r#"<dimension ref="A1:L4"/>"#), "{model}");
    // Labels moved with their rows: row 4 is the old row 5.
    assert!(model.contains(r#"<c r="B4" t="inlineStr"><is><t xml:space="preserve">Метка 5"#));
    // Formulas: ranges across the cut shrink, references below it move.
    assert!(model.contains("<f>SUM(A1:A4)</f>"), "{model}");
    assert!(model.contains("<f>A3*2</f>"), "{model}");
    assert!(model.contains("<f>A2+A3</f>"), "{model}");
    assert!(model.contains("<f>SUM(A3:A4)</f>"), "{model}");
    // The shared formula's master was in the cut row; its children survive.
    assert_eq!(model.matches("<f>$A$1*2</f>").count(), 2, "{model}");
    // Merge in the cut row gone, the one below moved.
    assert!(model.contains(r#"<mergeCells count="2">"#), "{model}");
    assert!(model.contains(r#"<mergeCell ref="D3:E4"/>"#) && !model.contains("A3:B3"));
    // Conditional format of the cut row gone, the other one moved.
    assert_eq!(model.matches("<conditionalFormatting").count(), 1);
    assert!(model.contains(r#"sqref="B4""#) && model.contains(r#"LEFT($A$4,1)="9""#));
    // Validation of the cut row gone, the other one moved (range and cell).
    assert!(model.contains(r#"<dataValidations count="1">"#), "{model}");
    assert!(
        model.contains(r#"sqref="L4"><formula1>$A$3:$A$4</formula1>"#),
        "{model}"
    );
    // Other sheets' formulas follow the model sheet.
    let passport = part(&t, 1);
    assert!(passport.contains("<f>'2. Модель'!C3*2</f>"), "{passport}");
    assert!(
        passport.contains("<f>SUM('2. Модель'!A1:A4)</f>"),
        "{passport}"
    );
}

#[test]
fn manifest_lists_template_addresses_and_the_cut_rows() {
    let t = build("").unwrap();
    let sheet = &t.manifest.sheets[2];
    assert_eq!(sheet.deleted_rows, [3]);
    assert!(
        t.manifest.sheets[..2]
            .iter()
            .all(|s| s.deleted_rows.is_empty())
    );
    let addrs: Vec<&str> = sheet.cells.iter().map(|c| c.addr.as_str()).collect();
    assert!(addrs.contains(&"D3") && addrs.contains(&"C4"), "{addrs:?}");
    assert!(addrs.iter().all(|a| !a.ends_with('5')), "{addrs:?}");
    let d3 = sheet.cells.iter().find(|c| c.addr == "D3").unwrap();
    assert_eq!(d3.formula.as_deref(), Some("A2+A3"));
}

#[test]
fn live_formula_reading_a_cut_row_is_an_error() {
    let err = build(r#"<c r="F4"><f>A3+1</f><v>8</v></c>"#).unwrap_err();
    assert!(err.contains("F4") && err.contains("Удалить"), "{err}");
}

#[test]
fn formula_in_a_cut_row_reading_its_own_row_does_not_fail() {
    let t = build(r#"<c r="D3"><f>C3*2</f><v>20</v></c>"#).unwrap();
    let model = part(&t, 2);
    assert!(
        !model.contains("C3*2") && !model.contains("#REF!"),
        "{model}"
    );
}

#[test]
fn hyperlink_in_a_cut_row_is_dropped_and_the_others_shift() {
    let links = concat!(
        r#"<hyperlinks><hyperlink ref="B3" location="A1"/>"#,
        r#"<hyperlink ref="B5" location="A1"/></hyperlinks>"#,
    );
    let t = build_with("", links).unwrap();
    let model = part(&t, 2);
    assert_eq!(model.matches("<hyperlink ").count(), 1, "{model}");
    assert!(model.contains(r#"<hyperlink ref="B4""#), "{model}");
}

#[test]
fn rule_over_a_range_that_starts_in_a_cut_row_keeps_the_surviving_rows() {
    let tail = concat!(
        concat!(
            r#"<conditionalFormatting sqref="F3:F5"><cfRule type="expression" dxfId="0" "#,
            r#"priority="3"><formula>$A3&gt;7</formula></cfRule></conditionalFormatting>"#,
        ),
        concat!(
            r#"<dataValidations count="1"><dataValidation type="whole" "#,
            r#"operator="greaterThan" sqref="G3:G5"><formula1>$A3</formula1></dataValidation>"#,
            r#"</dataValidations>"#,
        ),
    );
    let t = build_with("", tail).unwrap();
    let model = part(&t, 2);
    // Row 3 is cut; F3:F5 is now F3:F4 (old rows 4-5) and its formula, written
    // for the first cell, reads the row of the new first cell (old row 4).
    assert!(
        model.contains(r#"<conditionalFormatting sqref="F3:F4">"#)
            && model.contains("<formula>$A3&gt;7</formula>"),
        "{model}"
    );
    assert!(
        model.contains(r#"sqref="G3:G4"><formula1>$A3</formula1>"#),
        "{model}"
    );
}

#[test]
fn rules_wholly_inside_cut_rows_are_reported() {
    let (_, notes) = build_noted("", "").unwrap();
    assert!(
        notes.iter().any(|n| n.contains("conditional format B3")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.contains("data validation L3")),
        "{notes:?}"
    );
}

#[test]
fn elements_that_would_point_at_wrong_rows_after_the_cut_are_refused() {
    for tail in [
        r#"<autoFilter ref="A1:L5"/>"#,
        r#"<rowBreaks count="1"><brk id="4" max="16383" man="1"/></rowBreaks>"#,
        r#"<extLst><ext uri="{x}"><x14:conditionalFormattings/></ext></extLst>"#,
    ] {
        let err = build_with("", tail).unwrap_err();
        assert!(err.contains("holds row references"), "{tail}: {err}");
    }
}
