//! The guards that keep forbidden data and out-of-sheet formulas out of the
//! exported file: the package scan, the sheet rewrite and the formula check.
#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting)] // why: test code

mod common;

use calc::{
    export::scan_forbidden,
    model::{CalcFailure, CalcModel},
};
use common::{
    export::{INSTR, PASS, model_with_patched_part, tables_for, template, zip_with},
    params, sheet,
    xlsx_read::{cells, read_package},
};
use export_model::ScrubRules;
use serde_json::Value;

const S_INSTR: &str = "xl/worksheets/sheet1.xml";
const S_PASS: &str = "xl/worksheets/sheet2.xml";
const S_MAIN: &str = "xl/worksheets/sheet4.xml";
const PASS_FORMULA: &str = "<f>'2. Модель'!C25*2</f>";
const MAIN_CONSTANT: &str = r#"<c r="C25" s="4"><v>10</v></c>"#;

fn hit(name: &str, data: &[u8]) -> bool {
    !scan_forbidden(&zip_with(name, data), &template().scrub).is_empty()
}

/// Scan rules of the 11-sheet template: the closed `3.1` is removed, `5.1` is kept.
fn eleven_rules() -> ScrubRules {
    ScrubRules::new(vec!["3.1 Расчет САРЕХ ПАТ".to_owned()])
}

#[test]
fn scan_passes_with_a_kept_sheet_name() {
    let xml = "<sheet name=\"5.1 САРЕХ ПАТ\"/>".as_bytes();
    assert_eq!(
        scan_forbidden(&zip_with("xl/workbook.xml", xml), &eleven_rules()),
        vec![]
    );
}

#[test]
fn scan_flags_a_closed_sheet_name_in_any_part() {
    let name = "3.1 Расчет САРЕХ ПАТ";
    for part in [
        "xl/sharedStrings.xml",
        "docProps/app.xml",
        "xl/worksheets/_rels/a.rels",
    ] {
        let found = scan_forbidden(&zip_with(part, name.as_bytes()), &eleven_rules());
        assert!(!found.is_empty(), "{part}");
    }
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn unc_path_needs_a_host_and_a_closing_backslash() {
    // Two backslashes alone, or with a host that is not closed, are no path.
    assert!(!hit("a.xml", br"\\ x"));
    assert!(!hit("a.xml", br"\\\ x"));
    assert!(!hit("a.xml", br"\\srv end"));
    // A pair that is no path does not hide a later one.
    assert!(hit("a.xml", br"\\ x \\srv\share"));
    assert!(hit("a.xml", br"ab\\ c\\srv\share"));
    assert!(hit("a.xml", br"\\srv\share"));
}

#[test]
fn unc_path_is_found_in_utf16_at_either_byte_parity() {
    let path = utf16(r"\\srv\share\f.xlsx");
    assert!(hit("a.bin", &path));
    let odd: Vec<u8> = [b"x".as_slice(), &path].concat();
    assert!(hit("a.bin", &odd));
}

#[test]
fn external_reference_is_a_finding_only_inside_a_formula_element() {
    let sheet = |xml: &[u8]| hit("xl/worksheets/s.xml", xml);
    assert!(sheet(b"<f>[1]x</f>"), "formula without a parent element");
    assert!(
        sheet(b"<c><f><x>a</x>[1]</f></c>"),
        "after a nested element"
    );
    assert!(!sheet(b"<c><v>[1]</v></c>"), "text outside a formula");
    assert!(!sheet(b"<c><f>A1</f><v>[1]</v></c>"), "after the formula");
}

fn internal_message(err: CalcFailure) -> String {
    match err {
        CalcFailure::Internal(msg) => msg,
        other => panic!("{other:?}"),
    }
}

/// Export of a model whose main sheet has `inner` in the unplanned cell C25.
fn export_with_cell_xml(inner: &str) -> Result<Vec<u8>, CalcFailure> {
    let cell = format!(r#"<c r="C25" s="4">{inner}<v>10</v></c>"#);
    model_with_patched_part(S_MAIN, MAIN_CONSTANT, &cell).export(&params(&[]))
}

#[test]
fn formula_naming_a_foreign_sheet_is_refused_in_every_form() {
    for formula in [
        "<f>Other!A1</f>",
        "<f><![CDATA[Other!A1]]></f>",
        "<f>Other!A1+<x>1</x>+1</f>",
    ] {
        let msg = internal_message(export_with_cell_xml(formula).unwrap_err());
        assert!(msg.contains("names the sheet Other"), "{formula}: {msg}");
    }
    // The same in a cell the plan rewrites.
    let planned = model_with_patched_part(S_PASS, PASS_FORMULA, "<f>Other!A1</f>");
    let msg = internal_message(planned.export(&params(&[])).unwrap_err());
    assert!(msg.contains("names the sheet Other"), "{msg}");
}

#[test]
fn formula_text_is_joined_across_nested_elements() {
    assert!(export_with_cell_xml("<f>C26<x>&amp;</x>C26</f>").is_ok());
}

#[test]
fn broken_sheet_xml_is_reported_with_the_parser_message() {
    let broken = model_with_patched_part(S_PASS, PASS_FORMULA, "<f>A1</g>");
    let msg = internal_message(broken.export(&params(&[])).unwrap_err());
    assert!(msg.contains(PASS) && msg.contains("xml: "), "{msg}");
}

#[test]
fn empty_derived_cells_follow_the_manifest_type() {
    // The model sheet has no cells at all: every derived cell evaluates to empty.
    let mut tables = tables_for(&template());
    tables.insert(
        INSTR.to_owned(),
        sheet(&[("A1", Value::from("Инструкция"))]),
    );
    let bytes = CalcModel::from_tables(&tables)
        .unwrap()
        .export(&params(&[]))
        .unwrap();
    let instr = cells(&read_package(&bytes), S_INSTR);
    // A2 is typed as a number: a numeric zero.
    assert_eq!(
        (instr["A2"].t.as_deref(), instr["A2"].v.as_deref()),
        (None, Some("0"))
    );
    assert!(instr["A2"].inline.is_none());
    // A3 is typed as text: an empty string.
    assert_eq!(instr["A3"].t.as_deref(), Some("inlineStr"));
    assert_eq!(instr["A3"].inline.as_deref(), Some(""));
}
