#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting, clippy::too_many_lines)] // why: test code

mod support;

use catalog_import::form_schema::{self, FormSchemaError};
use catalog_import::report::Report;
use catalog_import::xlsx;
use serde_json::{Value, json};
use support::{Book, row, sheet_xml, styles_xml, txt};

const GREEN: u32 = 1;
const YELLOW: u32 = 2;

fn num(r: &str, v: &str) -> String {
    format!(r#"<c r="{r}"><v>{v}</v></c>"#)
}

/// Helper cell with a formula and a dummy cached value.
fn helper(r: &str, formula: &str) -> String {
    format!(r#"<c r="{r}"><f>{formula}</f><v>0</v></c>"#)
}

/// Field row: number, label, green value cell and optional extra cells.
fn field_row(n: u32, value: &str, extra: &[String]) -> String {
    let mut cells = vec![
        num(&format!("A{n}"), &(n - 21).to_string()),
        txt(&format!("B{n}"), 0, &format!("Поле {n}")),
        txt(&format!("C{n}"), GREEN, value),
    ];
    cells.extend_from_slice(extra);
    row(n, &cells)
}

fn legend() -> String {
    row(6, &[txt("P6", GREEN, "ввод")]) + &row(8, &[txt("P8", YELLOW, "справочник")])
}

fn dv(sqref: &str, formula: &str) -> String {
    format!(
        "<dataValidation type=\"list\" sqref=\"{sqref}\"><formula1>{formula}</formula1>\
            </dataValidation>"
    )
}

/// Lookup sheet «Таблица»: B:C medium -> name, D values, F:H pressure -> name,
/// I:K diameters.
fn lookup_sheet() -> String {
    let cells = |r: u32, c: &[(&str, &str)]| {
        row(
            r,
            &c.iter()
                .map(|(col, v)| txt(&format!("{col}{r}"), 0, v))
                .collect::<Vec<_>>(),
        )
    };
    let rows = [
        cells(
            1,
            &[
                ("B", "Нефть"),
                ("C", "НефтьСп"),
                ("D", "16"),
                ("F", "16"),
                ("H", "Д16"),
                ("I", "50"),
            ],
        ),
        cells(
            2,
            &[
                ("B", "Газ"),
                ("C", "ГазСп"),
                ("D", "40"),
                ("F", "40"),
                ("H", "Д40"),
                ("I", "80"),
                ("J", "100"),
            ],
        ),
        cells(
            3,
            &[("D", "160"), ("F", "160"), ("H", "Д160"), ("J", "150")],
        ),
        cells(4, &[("D", "40"), ("K", "200")]),
        cells(5, &[("D", "16")]),
    ];
    sheet_xml(&rows.concat(), "")
}

fn build(
    model_rows: &str,
    validations: &str,
    names: &[(&str, &str)],
) -> Result<Value, FormSchemaError> {
    let dir = tempfile::tempdir().unwrap();
    let tail = format!(r#"<dataValidations count="9">{validations}</dataValidations>"#);
    let mut book = Book::new()
        .sheet(
            "2. Модель",
            sheet_xml(&format!("{}{model_rows}", legend()), &tail),
        )
        .sheet("Таблица", lookup_sheet())
        .styles(styles_xml(&["FFCCFFCC", "FFFFFFCC"], &[0, 2, 3]));
    for (n, r) in names {
        book = book.defined_name(n, r);
    }
    let wb = xlsx::open(&book.write(dir.path())).unwrap();
    form_schema::extract(&wb, &mut Report::default())
}

const NAMES: &[(&str, &str)] = &[
    ("НефтьСп", "Таблица!$D$1:$D$3"),
    ("ГазСп", "Таблица!$D$4:$D$5"),
];

const VLOOKUP_22: &str = "VLOOKUP($C$22,Таблица!$B$1:$C$2,2,0)";

fn dep_validations() -> String {
    dv("C22", r#""Нефть,Газ""#) + &dv("C23", "INDIRECT($X$22)")
}

fn field<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
        .unwrap()
}

#[test]
fn indirect_with_vlookup_helper_expands_options_by_parent_value() {
    let s = build(&two_rows(Some(VLOOKUP_22)), &dep_validations(), NAMES).unwrap();
    let f = field(&s, "p23");
    assert_eq!(f["kind"], "select");
    assert_eq!(f["options"], json!([]));
    assert_eq!(
        f["options_by"],
        json!({"depends_on": "p22", "map": {
            "Нефть": ["16", "40", "160"], "Газ": ["40", "16"]}})
    );
}

#[test]
fn chained_dependency_uses_union_of_parent_options() {
    let rows = row(15, &[txt("A15", 0, "1. ГРУППА")])
        + &field_row(22, "Нефть", &[helper("X22", VLOOKUP_22)])
        + &field_row(
            23,
            "16",
            &[helper("X23", "VLOOKUP(C23,Таблица!$F$1:$H$3,3,0)")],
        )
        + &field_row(24, "50", &[]);
    let v = dep_validations() + &dv("C24", "INDIRECT($X$23)");
    let names: Vec<(&str, &str)> = NAMES
        .iter()
        .copied()
        .chain([
            ("Д16", "Таблица!$I$1:$I$1"),
            ("Д40", "Таблица!$I$2:$J$2"),
            ("Д160", "Таблица!$J$3:$K$4"),
        ])
        .collect();
    let s = build(&rows, &v, &names).unwrap();
    assert_eq!(
        field(&s, "p23")["options_by"]["map"]["Нефть"],
        json!(["16", "40", "160"])
    );
    assert_eq!(
        field(&s, "p24")["options_by"],
        json!({"depends_on": "p23", "map": {
            "16": ["50"], "40": ["80", "100"], "160": ["150", "200"]}})
    );
    assert_eq!(field(&s, "p24")["options"], json!([]));
}

fn two_rows(x22: Option<&str>) -> String {
    let helper = x22.map_or_default(|f| vec![helper("X22", f)]);
    row(15, &[txt("A15", 0, "1. ГРУППА")])
        + &field_row(22, "Нефть", &helper)
        + &field_row(23, "16", &[])
}

fn unresolved(r: Result<Value, FormSchemaError>) -> (String, String, String) {
    match r.unwrap_err() {
        FormSchemaError::UnresolvedIndirect {
            cell,
            formula,
            reason,
        } => (cell, formula, reason),
        other => panic!("wrong error: {other:?}"),
    }
}

#[test]
fn indirect_without_helper_formula_is_an_error() {
    let (cell, formula, _) = unresolved(build(&two_rows(None), &dep_validations(), NAMES));
    assert_eq!(cell, "X22");
    assert_eq!(formula, "INDIRECT($X$22)");
}

#[test]
fn indirect_with_unsupported_helper_formula_is_an_error() {
    let (cell, formula, _) = unresolved(build(
        &two_rows(Some("IF(C22=1,2,3)")),
        &dep_validations(),
        NAMES,
    ));
    assert_eq!((cell.as_str(), formula.as_str()), ("X22", "IF(C22=1,2,3)"));
}

/// The refusal for `formula` in X22: checks the cell and returns the reason.
fn x22_reason(formula: &str, names: &[(&str, &str)]) -> String {
    let (cell, got, reason) =
        unresolved(build(&two_rows(Some(formula)), &dep_validations(), names));
    assert_eq!((cell.as_str(), got.as_str()), ("X22", formula));
    reason
}

#[test]
fn indirect_with_unknown_defined_name_is_an_error() {
    let names = [("НефтьСп", "Таблица!$D$1:$D$3")]; // ГазСп is missing
    let reason = x22_reason(VLOOKUP_22, &names);
    assert!(reason.contains("ГазСп"), "{reason}");
}

#[test]
fn indirect_with_ref_error_name_is_an_error() {
    let names = [("НефтьСп", "Таблица!$D$1:$D$3"), ("ГазСп", "#REF!")];
    let reason = x22_reason(VLOOKUP_22, &names);
    assert!(reason.contains("ГазСп"), "{reason}");
}

#[test]
fn parent_value_missing_in_lookup_table_is_an_error() {
    // Table B1:C1 only knows «Нефть»; «Газ» is not found.
    let reason = x22_reason("VLOOKUP($C$22,Таблица!$B$1:$C$1,2,0)", NAMES);
    assert!(reason.contains("Газ"), "{reason}");
}

#[test]
fn indirect_with_unknown_parent_field_is_an_error() {
    let f = "VLOOKUP($C$30,Таблица!$B$1:$C$2,2,0)";
    let (cell, formula, _) = unresolved(build(&two_rows(Some(f)), &dep_validations(), NAMES));
    assert_eq!((cell.as_str(), formula.as_str()), ("X22", f));
}

#[test]
fn non_dependent_select_keeps_static_options() {
    let s = build(&two_rows(None), &dv("C22", r#""Нефть,Газ""#), NAMES).unwrap();
    let f = field(&s, "p22");
    assert_eq!(f["options"], json!(["Нефть", "Газ"]));
    assert!(f.get("options_by").is_none());
}

// ---- fix round 1 ----

fn helper_error(formula: &str, reason_has: &str) {
    let (cell, f, reason) = unresolved(build(&two_rows(Some(formula)), &dep_validations(), NAMES));
    assert_eq!((cell.as_str(), f.as_str()), ("X22", formula));
    assert!(reason.contains(reason_has), "{reason}");
}

#[test]
fn relative_indirect_over_multi_row_sqref_is_an_error() {
    let v = dv("C22", r#""Нефть,Газ""#) + &dv("C23:C24", "INDIRECT(X22)");
    let (cell, formula, reason) = unresolved(build(&two_rows(Some(VLOOKUP_22)), &v, NAMES));
    assert_eq!((cell.as_str(), formula.as_str()), ("C23", "INDIRECT(X22)"));
    assert!(reason.contains("relative"), "{reason}");
}

#[test]
fn relative_indirect_over_single_row_sqref_is_accepted() {
    for arg in ["X22", "X$22", "$X$22"] {
        let v = dv("C22", r#""Нефть,Газ""#) + &dv("C23:E23", &format!("INDIRECT({arg})"));
        let s = build(&two_rows(Some(VLOOKUP_22)), &v, NAMES).unwrap();
        assert_eq!(field(&s, "p23")["options_by"]["depends_on"], "p22", "{arg}");
    }
    let v = dv("C22", r#""Нефть,Газ""#) + &dv("C23:C24", "INDIRECT(X$22)");
    assert!(build(&two_rows(Some(VLOOKUP_22)), &v, NAMES).is_ok());
}

#[test]
fn vlookup_key_from_foreign_column_is_an_error() {
    helper_error("VLOOKUP($H$22,Таблица!$B$1:$C$2,2,0)", "not a value cell");
}

#[test]
fn vlookup_column_index_beyond_range_is_an_error() {
    helper_error("VLOOKUP($C$22,Таблица!$B$1:$C$2,3,0)", "outside");
}

#[test]
fn vlookup_column_index_zero_is_an_error() {
    helper_error("VLOOKUP($C$22,Таблица!$B$1:$C$2,0,0)", "outside");
}

#[test]
fn vlookup_with_true_or_missing_exact_flag_is_an_error() {
    helper_error("VLOOKUP($C$22,Таблица!$B$1:$C$2,2,TRUE)", "exact");
    helper_error("VLOOKUP($C$22,Таблица!$B$1:$C$2,2)", "4 arguments");
}

#[test]
fn same_sheet_lookup_table_resolves_on_the_model_sheet() {
    let rows = two_rows(Some("VLOOKUP($C$22,$M$30:$N$31,2,0)"))
        + &row(30, &[txt("M30", 0, "Нефть"), txt("N30", 0, "НефтьСп")])
        + &row(31, &[txt("M31", 0, "Газ"), txt("N31", 0, "ГазСп")]);
    let s = build(&rows, &dep_validations(), NAMES).unwrap();
    assert_eq!(
        field(&s, "p23")["options_by"]["map"]["Газ"],
        json!(["40", "16"])
    );
}

#[test]
fn parent_without_options_is_an_error() {
    let (cell, _, reason) = unresolved(build(
        &two_rows(Some(VLOOKUP_22)),
        &dv("C23", "INDIRECT($X$22)"),
        NAMES,
    ));
    assert_eq!(cell, "X22");
    assert!(reason.contains("no known options"), "{reason}");
}

#[test]
fn dependency_cycle_is_an_error() {
    let rows = row(15, &[txt("A15", 0, "1. ГРУППА")])
        + &field_row(
            22,
            "Нефть",
            &[helper("X22", "VLOOKUP($C$23,Таблица!$B$1:$C$2,2,0)")],
        )
        + &field_row(23, "16", &[helper("X23", VLOOKUP_22)]);
    let v = dv("C22", "INDIRECT($X$22)") + &dv("C23", "INDIRECT($X$23)");
    let (cell, _, reason) = unresolved(build(&rows, &v, NAMES));
    assert_eq!(cell, "X22");
    assert!(reason.contains("no known options"), "{reason}");
}

#[test]
fn valid_name_with_later_ref_duplicate_still_resolves() {
    let names = [
        ("НефтьСп", "Таблица!$D$1:$D$3"),
        ("ГазСп", "Таблица!$D$4:$D$5"),
        ("НефтьСп", "#REF!"),
    ];
    let s = build(&two_rows(Some(VLOOKUP_22)), &dep_validations(), &names).unwrap();
    assert_eq!(
        field(&s, "p23")["options_by"]["map"]["Нефть"],
        json!(["16", "40", "160"])
    );
}
