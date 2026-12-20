#![allow(clippy::unwrap_used)]
#![allow(
    clippy::excessive_nesting,
    clippy::too_many_arguments,
    clippy::too_many_lines
)] // why: test code

mod support;

use catalog_import::form_schema::{self, FormSchemaError};
use catalog_import::report::Report;
use catalog_import::xlsx;
use serde_json::{Value, json};
use support::{Book, num, sheet_xml, styles_xml, txt};

// Styles: s=1 green, s=2 yellow, s=3 red (not a legend colour).
const GREEN: u32 = 1;
const YELLOW: u32 = 2;
const RED: u32 = 3;

fn row(n: u32, hidden: bool, cells: &[String]) -> String {
    let h = if hidden { r#" hidden="1""# } else { "" };
    format!(r#"<row r="{n}"{h}>{}</row>"#, cells.concat())
}

fn legend() -> String {
    row(6, false, &[txt("P6", GREEN, "ввод")]) + &row(8, false, &[txt("P8", YELLOW, "справочник")])
}

const VALIDATIONS: &str = concat!(
    r#"<dataValidations count="2"><dataValidation type="list" sqref="C17"><formula1>"#,
    r#""Да,Нет"</formula1></dataValidation><dataValidation type="list" sqref="D19"><formula1>"#,
    r#""А,Б,В"</formula1></dataValidation></dataValidations>"#,
);

/// Row 20: the series field «Серия» with ten year captions in `C..L`.
fn series_header() -> String {
    let years: Vec<String> = ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"]
        .iter()
        .enumerate()
        .map(|(i, c)| txt(&format!("{c}20"), 0, &format!("{} год", i + 1)))
        .collect();
    row(
        20,
        false,
        &[num("A20", 0, "4"), txt("B20", 0, "Серия")]
            .into_iter()
            .chain(years)
            .collect::<Vec<_>>(),
    )
}

/// Rows 15..: group, subgroup, input select, reference text, triple, series, hidden single.
fn body() -> String {
    let triple_formula = r#"<c r="E19"><f>IF(C19&lt;&gt;D19,D19,C19)</f><v>20</v></c>"#.to_owned();
    let shares: Vec<String> = ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"]
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let s = if i % 2 == 0 { GREEN } else { YELLOW };
            if i == 3 {
                format!(r#"<c r="{c}21" s="{s}"/>"#)
            } else {
                num(&format!("{c}21"), s, &format!("0.{i}"))
            }
        })
        .collect();
    [
        row(15, false, &[txt("A15", 0, "1. ГРУППА")]),
        row(16, false, &[txt("B16", 0, "Подгруппа")]),
        row(
            17,
            false,
            &[
                num("A17", 0, "1"),
                txt("B17", 0, "Тип"),
                txt("C17", GREEN, "Да"),
                txt("G17", 0, "Подсказка"),
            ],
        ),
        row(
            18,
            false,
            &[
                num("A18", 0, "2"),
                txt("B18", 0, "Справка"),
                txt("C18", YELLOW, "текст"),
            ],
        ),
        row(
            19,
            false,
            &[
                num("A19", 0, "3"),
                txt("B19", 0, "Тройка"),
                txt("C19", YELLOW, "А"),
                txt("D19", GREEN, "Б"),
                triple_formula,
            ],
        ),
        series_header(),
        row(21, true, &shares),
        row(
            22,
            true,
            &[
                num("A22", 0, "5"),
                txt("B22", 0, "Скрытое"),
                num("C22", GREEN, "7.50"),
            ],
        ),
    ]
    .concat()
}

/// A workbook with the model sheet holding `rows` and the data `validations`.
fn model_book(rows: &str, validations: &str) -> (tempfile::TempDir, xlsx::Workbook) {
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet("2. Модель", sheet_xml(rows, validations))
        .styles(styles_xml(
            &["FFCCFFCC", "FFFFFFCC", "FFFF0000"],
            &[0, 2, 3, 4],
        ))
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    (dir, wb)
}

fn extract_rows(legend_rows: &str, rows: &str) -> Result<(Value, Report), FormSchemaError> {
    let (_dir, wb) = model_book(&format!("{legend_rows}{rows}"), VALIDATIONS);
    let mut report = Report::default();
    let schema = form_schema::extract(&wb, &mut report)?;
    Ok((schema, report))
}

fn schema() -> Value {
    extract_rows(&legend(), &body()).unwrap().0
}

fn field<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
        .unwrap_or_else(|| panic!("no field {id}"))
}

#[test]
fn schema_version_is_2() {
    let s = schema();
    assert_eq!(s["schema_version"], 2);
    assert_eq!(s["fields"].as_array().unwrap().len(), 5);
}

#[test]
fn legend_fills_classify_input_and_reference() {
    let s = schema();
    assert_eq!(field(&s, "p17")["mode"], "input");
    assert_eq!(field(&s, "p17")["initial"], "Да");
    assert_eq!(field(&s, "p18")["mode"], "reference");
    assert_eq!(field(&s, "p18")["initial"], "текст");
    assert_eq!(field(&s, "p17")["hint"], "Подсказка");
    assert_eq!(field(&s, "p18")["hint"], "");
}

#[test]
fn triple_row_becomes_override_with_initial_from_default_cell() {
    let s = schema();
    let f = field(&s, "p19");
    assert_eq!(f["mode"], "override");
    assert_eq!(f["initial"], "А");
    assert_eq!(f["derived"], false);
    assert_eq!(f["kind"], "select");
    assert_eq!(f["options"], json!(["А", "Б", "В"]));
}

#[test]
fn series_pair_becomes_series_with_ten_initial_values() {
    let s = schema();
    let f = field(&s, "p20");
    assert_eq!(f["mode"], "series");
    assert_eq!(f["kind"], "number");
    assert_eq!(f["label"], "Серия");
    assert_eq!(
        f["initial"],
        json!([
            "0.0", "0.1", "0.2", "", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9"
        ])
    );
    assert_eq!(f["advanced"], true);
}

#[test]
fn hidden_rows_are_advanced() {
    let s = schema();
    assert_eq!(field(&s, "p22")["advanced"], true);
    assert_eq!(field(&s, "p22")["initial"], "7.50");
    assert_eq!(field(&s, "p17")["advanced"], false);
    assert_eq!(field(&s, "p19")["advanced"], false);
}

#[test]
fn groups_and_subgroups_are_tracked() {
    let s = schema();
    let f = field(&s, "p17");
    assert_eq!(f["group"], "1. ГРУППА");
    assert_eq!(f["subgroup"], "Подгруппа");
    assert_eq!(f["row"], 17);
    assert_eq!(f["label"], "Тип");
}

#[test]
fn kind_comes_from_validation_then_value_type() {
    let s = schema();
    assert_eq!(field(&s, "p17")["kind"], "select");
    assert_eq!(field(&s, "p17")["options"], json!(["Да", "Нет"]));
    assert_eq!(field(&s, "p18")["kind"], "text");
    assert_eq!(field(&s, "p22")["kind"], "number");
    assert_eq!(field(&s, "p22")["options"], json!([]));
}

#[test]
fn missing_legend_is_an_error() {
    let err = extract_rows(&row(8, false, &[txt("P8", YELLOW, "x")]), &body()).unwrap_err();
    assert!(matches!(err, FormSchemaError::LegendMissing { ref cell } if cell == "P6"));
}

#[test]
fn unmatched_fill_is_an_error_naming_the_cell() {
    let rows = body()
        + &row(
            27,
            false,
            &[
                num("A27", 0, "9"),
                txt("B27", 0, "Красное"),
                num("C27", RED, "1"),
            ],
        );
    let err = extract_rows(&legend(), &rows).unwrap_err();
    assert!(
        matches!(
            err, FormSchemaError::UnknownFill { ref cell, ref fill }
                if cell == "C27" && fill == "FFFF0000"
        ),
        "{err:?}"
    );
}

#[test]
fn triple_without_alternative_cell_is_an_error() {
    let rows = row(
        19,
        false,
        &[
            num("A19", 0, "3"),
            txt("B19", 0, "Тройка"),
            num("C19", YELLOW, "10"),
            r#"<c r="E19"><f>IF(C19&lt;&gt;D19,D19,C19)</f><v>10</v></c>"#.to_owned(),
        ],
    );
    let err = extract_rows(&legend(), &rows).unwrap_err();
    assert!(
        matches!(err, FormSchemaError::Unclassified { row: 19, .. }),
        "{err:?}"
    );
}

fn field_row(n: u32, cells: &[String]) -> String {
    let mut all = vec![
        num(&format!("A{n}"), 0, "9"),
        txt(&format!("B{n}"), 0, "Поле"),
    ];
    all.extend_from_slice(cells);
    row(n, false, &all)
}

#[test]
fn missing_legend_p8_is_an_error() {
    let err = extract_rows(&row(6, false, &[txt("P6", GREEN, "x")]), &body()).unwrap_err();
    assert!(
        matches!(err, FormSchemaError::LegendMissing { ref cell } if cell == "P8"),
        "{err:?}"
    );
}

#[test]
fn identical_legend_fills_are_an_error() {
    let legend = row(6, false, &[txt("P6", GREEN, "a")]) + &row(8, false, &[txt("P8", GREEN, "b")]);
    let err = extract_rows(&legend, &body()).unwrap_err();
    assert!(matches!(err, FormSchemaError::LegendCollision), "{err:?}");
}

#[test]
fn field_without_any_fill_is_unknown_fill_none() {
    // Style 0 has no solid fill.
    let rows = body() + &field_row(27, &[num("C27", 0, "1")]);
    let err = extract_rows(&legend(), &rows).unwrap_err();
    assert!(
        matches!(
            err, FormSchemaError::UnknownFill { ref cell, ref fill }
                if cell == "C27" && fill == "none"
        ),
        "{err:?}"
    );
    // No style attribute at all.
    let rows = body() + &field_row(28, &[r#"<c r="C28"><v>1</v></c>"#.to_owned()]);
    let err = extract_rows(&legend(), &rows).unwrap_err();
    assert!(
        matches!(
            err, FormSchemaError::UnknownFill { ref cell, ref fill }
                if cell == "C28" && fill == "none"
        ),
        "{err:?}"
    );
}

fn triple_row(c: u32, d: u32) -> String {
    row(
        19,
        false,
        &[
            num("A19", 0, "3"),
            txt("B19", 0, "Тройка"),
            num("C19", c, "10"),
            txt("D19", d, "Б"),
            r#"<c r="E19"><f>IF(C19&lt;&gt;D19,D19,C19)</f><v>10</v></c>"#.to_owned(),
        ],
    )
}

#[test]
fn triple_with_green_c_is_unclassified() {
    let err = extract_rows(&legend(), &triple_row(GREEN, GREEN)).unwrap_err();
    assert!(
        matches!(err, FormSchemaError::Unclassified { row: 19, .. }),
        "{err:?}"
    );
}

#[test]
fn triple_with_yellow_d_is_unclassified() {
    let err = extract_rows(&legend(), &triple_row(YELLOW, YELLOW)).unwrap_err();
    assert!(
        matches!(err, FormSchemaError::Unclassified { row: 19, .. }),
        "{err:?}"
    );
}

#[test]
fn labels_groups_and_hints_are_trimmed() {
    let rows = [
        row(15, false, &[txt("A15", 0, "  Группа \t")]),
        row(16, false, &[txt("B16", 0, " Под ")]),
        row(
            17,
            false,
            &[
                num("A17", 0, "1"),
                txt("B17", 0, "  Метка  "),
                txt("C17", GREEN, "Да"),
                txt("G17", 0, "  строка1\nстрока2  "),
            ],
        ),
    ]
    .concat();
    let s = extract_rows(&legend(), &rows).unwrap().0;
    let f = field(&s, "p17");
    assert_eq!(f["group"], "Группа");
    assert_eq!(f["subgroup"], "Под");
    assert_eq!(f["label"], "Метка");
    assert_eq!(f["hint"], "строка1\nстрока2");
}

fn extract_with(validations: &str, rows: &str) -> (Value, Report) {
    let (_dir, wb) = model_book(&format!("{}{rows}", legend()), validations);
    let mut report = Report::default();
    let schema = form_schema::extract(&wb, &mut report).unwrap();
    (schema, report)
}

fn simple_row(n: u32, label: &str, value_cell: &str) -> String {
    row(
        n,
        false,
        &[
            num(&format!("A{n}"), 0, &(n - 15).to_string()),
            txt(&format!("B{n}"), 0, label),
        ],
    )
    .replace("</row>", &format!("{value_cell}</row>"))
}

#[test]
fn empty_source_validation_falls_back_to_value_kind() {
    // B50:B51 do not exist in the sheet: the list source is blank.
    let v = concat!(
        r#"<dataValidations count="2"><dataValidation type="list" sqref="C17"><formula1>"#,
        r#"$B$50:$B$51</formula1></dataValidation><dataValidation type="list" sqref="C18">"#,
        r#"<formula1>$B$50:$B$51</formula1></dataValidation></dataValidations>"#,
    );
    let rows = row(15, false, &[txt("A15", 0, "1. ГРУППА")])
        + &simple_row(17, "Число", &num("C17", GREEN, "5"))
        + &simple_row(18, "Текст", &txt("C18", GREEN, "abc"));
    let (s, report) = extract_with(v, &rows);
    let (a, b) = (field(&s, "p17"), field(&s, "p18"));
    assert_eq!(
        (a["kind"].as_str(), b["kind"].as_str()),
        (Some("number"), Some("text"))
    );
    for f in [a, b] {
        assert_eq!(f["options"], json!([]));
        assert!(f.get("options_by").is_none_or(Value::is_null));
    }
    let notes = report.notes.join("\n");
    assert!(notes.contains("C17") && notes.contains("C18"), "{notes}");
    assert!(notes.contains("validation source is empty; treated as unrestricted"));
}

#[test]
fn validation_with_values_stays_select() {
    let v = concat!(
        r#"<dataValidations count="1"><dataValidation type="list" sqref="C17"><formula1>"#,
        r#""Да,Нет"</formula1></dataValidation></dataValidations>"#,
    );
    let rows = row(15, false, &[txt("A15", 0, "1. ГРУППА")])
        + &simple_row(17, "Выбор", &txt("C17", GREEN, "Да"));
    let (s, report) = extract_with(v, &rows);
    assert_eq!(field(&s, "p17")["kind"], "select");
    assert_eq!(field(&s, "p17")["options"], json!(["Да", "Нет"]));
    assert!(!report.notes.join("\n").contains("unrestricted"));
}

fn series_book(first_share: &str) -> Value {
    let shares: Vec<String> = ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"]
        .iter()
        .enumerate()
        .map(|(i, c)| {
            num(
                &format!("{c}21"),
                GREEN,
                if i == 0 { first_share } else { "0" },
            )
        })
        .collect();
    let rows =
        row(15, false, &[txt("A15", 0, "1. ГРУППА")]) + &series_header() + &row(21, true, &shares);
    extract_with("", &rows).0
}

#[test]
fn numeric_initial_with_exponent_becomes_plain_decimal() {
    let rows = row(15, false, &[txt("A15", 0, "1. ГРУППА")])
        + &simple_row(17, "Малое", &num("C17", GREEN, "3.5000000000000003E-2"))
        + &simple_row(18, "Большое", &num("C18", GREEN, "1.5E+3"));
    let (s, _) = extract_with("", &rows);
    assert_eq!(field(&s, "p17")["initial"], "0.035000000000000003");
    assert_eq!(field(&s, "p18")["initial"], "1500");
}

#[test]
fn series_initial_values_are_plain_decimals() {
    let s = series_book("1E-2");
    assert_eq!(field(&s, "p20")["initial"][0], "0.01");
    assert_eq!(field(&s, "p20")["initial"][1], "0");
}

#[test]
fn unrepresentable_exponent_initial_is_kept_raw_with_note() {
    let rows = row(15, false, &[txt("A15", 0, "1. ГРУППА")])
        + &simple_row(17, "Крошечное", &num("C17", GREEN, "1E-40"));
    let (s, report) = extract_with("", &rows);
    assert_eq!(field(&s, "p17")["initial"], "1E-40");
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("C17") && n.contains("kept raw"))
    );
}

fn formula_cell(r: &str, s: u32, formula: &str, cached: &str, string: bool) -> String {
    let t = if string { r#" t="str""# } else { "" };
    format!(r#"<c r="{r}" s="{s}"{t}><f>{formula}</f><v>{cached}</v></c>"#)
}

fn triple_with(c: &str, d: &str, row_no: u32) -> String {
    let e = format!(
        r#"<c r="E{row_no}"><f>IF(C{row_no}&lt;&gt;D{row_no},D{row_no},C{row_no})</f><v>1</v></c>"#
    );
    simple_row(row_no, "Тройка", &[c, d, e.as_str()].concat())
}

fn group15() -> String {
    row(15, false, &[txt("A15", 0, "1. ГРУППА")])
}

#[test]
fn derived_override_has_no_initial() {
    let rows = group15()
        + &triple_with(
            &formula_cell("C17", YELLOW, "Нормативы!B2*2", "4876141", false),
            &num("D17", GREEN, "4876141"),
            17,
        );
    let (s, _) = extract_with("", &rows);
    let f = field(&s, "p17");
    assert_eq!(f["mode"], "override");
    assert_eq!(f["initial"], Value::Null);
    assert_eq!(f["derived"], true);
    assert!(!s.to_string().contains("4876141"));
}

#[test]
fn constant_override_keeps_initial_from_default_cell() {
    // C and D differ here only to prove which cell supplies the default.
    let rows = group15() + &triple_with(&num("C17", YELLOW, "0.2"), &num("D17", GREEN, "0.9"), 17);
    let (s, _) = extract_with("", &rows);
    let f = field(&s, "p17");
    assert_eq!(f["initial"], "0.2");
    assert_eq!(f["derived"], false);
}

#[test]
fn derived_reference_has_no_initial() {
    let rows = group15()
        + &simple_row(
            17,
            "Справка",
            &formula_cell("C17", YELLOW, "Нормативы!A1", "Среднее", true),
        );
    let (s, _) = extract_with("", &rows);
    let f = field(&s, "p17");
    assert_eq!(f["mode"], "reference");
    assert_eq!(f["initial"], Value::Null);
    assert_eq!(f["derived"], true);
    assert!(!s.to_string().contains("Среднее"));
}

#[test]
fn constant_reference_keeps_initial() {
    let rows = group15() + &simple_row(17, "Справка", &txt("C17", YELLOW, "текст"));
    let (s, _) = extract_with("", &rows);
    let f = field(&s, "p17");
    assert_eq!(f["initial"], "текст");
    assert_eq!(f["derived"], false);
}

#[test]
fn constant_input_and_series_are_not_derived() {
    let s = schema();
    for id in ["p17", "p20", "p22"] {
        assert_eq!(field(&s, id)["derived"], false, "{id}");
    }
}

#[test]
fn kind_is_still_detected_for_derived_fields() {
    let v = concat!(
        r#"<dataValidations count="1"><dataValidation type="list" sqref="D19"><formula1>"#,
        r#""А,Б"</formula1></dataValidation></dataValidations>"#,
    );
    let rows = group15()
        + &simple_row(
            17,
            "Число",
            &formula_cell("C17", YELLOW, "Нормативы!A1", "12.5", false),
        )
        + &simple_row(
            18,
            "Текст",
            &formula_cell("C18", YELLOW, "Нормативы!A2", "abc", true),
        )
        + &triple_with(
            &formula_cell("C19", YELLOW, "Нормативы!A3", "А", true),
            &txt("D19", GREEN, "А"),
            19,
        )
        + &triple_with(
            &formula_cell("C20", YELLOW, "Нормативы!A4", "7", false),
            &num("D20", GREEN, "7"),
            20,
        );
    let (s, _) = extract_with(v, &rows);
    let kinds: Vec<(&str, bool, bool)> = ["p17", "p18", "p19", "p20"]
        .iter()
        .map(|id| {
            let f = field(&s, id);
            (
                f["kind"].as_str().unwrap(),
                f["derived"].as_bool().unwrap(),
                f["initial"].is_null(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("number", true, true),
            ("text", true, true),
            ("select", true, true),
            ("number", true, true)
        ]
    );
    assert_eq!(field(&s, "p19")["options"], json!(["А", "Б"]));
}

#[test]
fn derived_input_with_formula_default_has_no_initial() {
    let v = concat!(
        r#"<dataValidations count="1"><dataValidation type="list" sqref="C17"><formula1>"#,
        r#""А,Б"</formula1></dataValidation></dataValidations>"#,
    );
    let rows = group15()
        + &simple_row(
            17,
            "Ввод",
            &formula_cell("C17", GREEN, "Нормативы!A1", "А", true),
        )
        + &simple_row(18, "Константа", &txt("C18", GREEN, "Б"));
    let (s, _) = extract_with(v, &rows);
    let f = field(&s, "p17");
    assert_eq!(f["mode"], "input");
    assert_eq!(
        (f["initial"].is_null(), f["derived"].as_bool()),
        (true, Some(true))
    );
    assert_eq!(f["kind"], "select");
    assert_eq!(field(&s, "p18")["initial"], "Б");
    assert_eq!(field(&s, "p18")["derived"], false);
}

#[test]
fn skips_row_marked_delete() {
    // C17 is empty and unfilled: classifying it would fail, so the row must be skipped first.
    let rows = group15()
        + &simple_row(17, " удалить ", "")
        + &row(18, false, &[txt("B18", 0, "Остаток")])
        + &simple_row(19, "Живое", &txt("C19", GREEN, "Да"));
    let (s, report) = extract_with("", &rows);
    let ids: Vec<&str> = s["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["p19"]);
    assert_eq!(field(&s, "p19")["subgroup"], "Остаток");
    assert!(
        report
            .notes
            .contains(&"form schema: row 17 skipped (marked «Удалить»)".to_owned())
    );
}

#[test]
fn skips_delete_row_without_number_so_it_is_not_a_subgroup() {
    let rows = group15()
        + &row(17, false, &[txt("B17", 0, "Удалить")])
        + &simple_row(18, "Живое", &txt("C18", GREEN, "Да"));
    let (s, _) = extract_with("", &rows);
    assert_eq!(field(&s, "p18")["subgroup"], "");
}

#[test]
fn keeps_field_whose_label_contains_delete_word() {
    let rows = group15() + &simple_row(17, "Удалить лишнее", &txt("C17", GREEN, "Да"));
    let (s, _) = extract_with("", &rows);
    assert_eq!(field(&s, "p17")["label"], "Удалить лишнее");
}

/// Schema, bindings and report of a model sheet with `validations` and `rows`.
fn extract_full(
    validations: &str,
    rows: &str,
) -> Result<(Value, Vec<form_schema::Binding>, Report), FormSchemaError> {
    let (_dir, wb) = model_book(&format!("{}{rows}", legend()), validations);
    let mut report = Report::default();
    let (schema, bindings) = form_schema::extract_with_bindings(&wb, &mut report)?;
    Ok((schema, bindings, report))
}

#[test]
fn kind_and_binding_type_come_from_the_same_cell_type() {
    let rows = group15()
        + &simple_row(17, "Текст-число", &txt("C17", GREEN, "2024"))
        + &simple_row(18, "Число", &num("C18", GREEN, "2024"))
        + &simple_row(19, "Минус", &txt("C19", GREEN, "-inf"))
        + &simple_row(20, "Логика", r#"<c r="C20" s="1" t="b"><v>1</v></c>"#)
        + &simple_row(21, "Пусто", r#"<c r="C21" s="1"/>"#);
    let (s, bindings, _) = extract_full("", &rows).unwrap();
    for (id, want) in [
        ("p17", "text"),
        ("p18", "number"),
        ("p19", "text"),
        ("p20", "text"),
        ("p21", "text"),
    ] {
        let b = bindings.iter().find(|b| b.id == id).unwrap();
        assert_eq!(field(&s, id)["kind"], want, "{id}");
        assert_eq!(b.ty, Some(want), "{id}");
    }
}

#[test]
fn dropdown_keeps_the_binding_type_of_its_cell() {
    let v = concat!(
        r#"<dataValidations count="1"><dataValidation type="list" sqref="C17"><formula1>"#,
        r#""1,2"</formula1></dataValidation></dataValidations>"#,
    );
    let rows = group15() + &simple_row(17, "Выбор", &num("C17", GREEN, "1"));
    let (s, bindings, _) = extract_full(v, &rows).unwrap();
    assert_eq!(field(&s, "p17")["kind"], "select");
    assert_eq!(bindings[0].ty, Some("number"));
}

#[test]
fn unresolvable_static_list_is_an_error_naming_the_cell() {
    for formula in ["Нигде!$A$1:$A$3", "$A$1:$A$3,$B$1", "СМЕТА"] {
        let v = format!(
            "<dataValidations count=\"1\"><dataValidation type=\"list\" sqref=\"C17\">\
                <formula1>{formula}</formula1></dataValidation></dataValidations>"
        );
        let rows = group15() + &simple_row(17, "Выбор", &txt("C17", GREEN, "Да"));
        let err = extract_full(&v, &rows).unwrap_err();
        assert!(
            matches!(
                &err, FormSchemaError::UnresolvedList { cell, formula: f }
                    if cell == "C17" && f == formula
            ),
            "{formula}: {err}"
        );
    }
}

#[test]
fn numeric_dropdown_options_and_initial_use_excel_general_text() {
    let v = concat!(
        r#"<dataValidations count="1"><dataValidation type="list" sqref="C17"><formula1>"#,
        r#"$H$30:$H$31</formula1></dataValidation></dataValidations>"#,
    );
    let rows = group15()
        + &simple_row(17, "Ставка", &num("C17", GREEN, "0.30000000000000004"))
        + &row(30, false, &[num("H30", 0, "0.30000000000000004")])
        + &row(31, false, &[num("H31", 0, "1.5999999999999999")]);
    let (s, _, _) = extract_full(v, &rows).unwrap();
    let f = field(&s, "p17");
    assert_eq!(f["options"], json!(["0.3", "1.6"]));
    assert_eq!(f["initial"], "0.3");
}

#[test]
fn parameter_row_below_the_field_area_is_an_error() {
    let rows = group15() + &simple_row(149, "Поздний", &num("C149", GREEN, "1"));
    let err = extract_full("", &rows).unwrap_err();
    assert!(
        matches!(err, FormSchemaError::FieldBeyondArea { row: 149 }),
        "{err}"
    );
    // A leftover marked «Удалить» there is fine.
    let rows = group15() + &simple_row(149, "Удалить", &num("C149", GREEN, "1"));
    extract_full("", &rows).unwrap();
}
