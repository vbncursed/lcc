#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting, clippy::too_many_lines)] // why: test code

mod support;

use std::collections::BTreeMap;

use catalog_import::model::{self, MODEL_SHEETS, ModelError};
use catalog_import::report::Report;
use catalog_import::xlsx::{self, Workbook, XlsxError};
use catalog_import::{binding, form_schema};
use serde_json::{Value, json};
use support::{Book, num, row, sheet_xml, styles_xml, txt};

const SHEET: &str = "2. Модель";

type Tables = BTreeMap<String, Vec<Value>>;

fn open(book: &Book) -> (tempfile::TempDir, Workbook) {
    let dir = tempfile::tempdir().unwrap();
    let wb = xlsx::open(&book.write(dir.path())).unwrap();
    (dir, wb)
}

fn model_of(book: Book) -> (Result<Tables, ModelError>, Report) {
    let (_dir, wb) = open(&book.pad_model_sheets());
    let mut report = Report::default();
    let out = model::extract(&wb, &mut report);
    (out, report)
}

fn rows_of(rows: &str) -> Vec<Value> {
    let (t, _) = model_of(Book::new().sheet(SHEET, sheet_xml(rows, "")));
    t.unwrap().remove(SHEET).unwrap()
}

fn cell_of(rows: &str, col: &str) -> Value {
    rows_of(rows).remove(0)[col].clone()
}

#[test]
fn typed_cells_distinguish_number_text_bool_error() {
    let rows = rows_of(concat!(
        r#"<row r="1"><c r="A1"><v>40</v></c><c r="B1" t="inlineStr"><is><t>40</t></is>"#,
        r#"</c><c r="C1" t="b"><v>1</v></c><c r="D1" t="e"><v>#N/A</v></c><c r="F1"><v>"#,
        r#"1.5E-2</v></c></row>"#,
    ));
    assert_eq!(
        rows,
        vec![json!({"_row": 1, "A": 40, "B": "40", "C": true, "D": {"e": "#N/A"}, "F": 0.015})]
    );
}

#[test]
fn whole_numbers_become_integers_only_below_two_to_the_53() {
    let cell = |v: &str| {
        cell_of(
            &format!(r#"<row r="1"><c r="A1"><v>{v}</v></c></row>"#),
            "A",
        )
    };
    assert!(cell("8999999999999999").is_i64());
    assert!(cell("9000000000000000").is_f64());
    assert!(cell("-8999999999999999").is_i64());
    assert!(cell("-9000000000000000").is_f64());
}

#[test]
fn shared_string_that_looks_numeric_stays_text() {
    let book = Book::new()
        .sheet(
            SHEET,
            sheet_xml(r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>"#, ""),
        )
        .shared_strings(format!(
            r#"<?xml version="1.0"?><sst xmlns="{}"><si><t>40</t></si></sst>"#,
            support::NS
        ));
    let (t, _) = model_of(book);
    assert_eq!(t.unwrap()[SHEET][0]["A"], json!("40"));
}

#[test]
fn shared_string_index_out_of_range_is_an_error() {
    let (t, _) = model_of(Book::new().sheet(
        SHEET,
        sheet_xml(r#"<row r="3"><c r="B3" t="s"><v>5</v></c></row>"#, ""),
    ));
    assert!(matches!(
        t.unwrap_err(),
        ModelError::BadSharedStringIndex { sheet, cell } if sheet == SHEET && cell == "B3"
    ));
}

#[test]
fn formula_error_cell_without_cached_value_is_na() {
    let c = cell_of(r#"<row r="1"><c r="A1" t="e"><f>1/0</f></c></row>"#, "A");
    assert_eq!(c, json!({"f": "1/0", "v": {"e": "#N/A"}}));
}

#[test]
fn formula_referencing_a_skipped_sheet_fails_the_import() {
    let book = Book::new()
        .sheet(
            SHEET,
            sheet_xml(
                concat!(
                    r#"<row r="2"><c r="B2"><f>SUM(Нормативы!A1,'Вспом.листы -->'!$B$3)</f>"#,
                    r#"<v>1</v></c></row>"#,
                ),
                "",
            ),
        )
        .sheet("Вспом.листы -->", sheet_xml("", ""));
    let (t, _) = model_of(book);
    match t.unwrap_err() {
        ModelError::ReferencesSkippedSheet {
            sheet,
            cell,
            target,
        } => {
            assert_eq!(
                (sheet.as_str(), cell.as_str(), target.as_str()),
                (SHEET, "B2", "Вспом.листы -->")
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn hidden_variation_sheet_is_imported_as_model_sheet() {
    let book = Book::new()
        .sheet(
            "Вариативность СМ",
            sheet_xml(
                r#"<row r="8"><c r="I8" t="inlineStr"><is><t>ГПАТ</t></is></c></row>"#,
                "",
            ),
        )
        .sheet(
            "БД ОРЕХ сталь",
            sheet_xml(
                concat!(
                    r#"<row r="4"><c r="E4" t="str"><f>'Вариативность СМ'!$I$8</f><v>ГПАТ</v>"#,
                    r#"</c></row>"#,
                ),
                "",
            ),
        );
    let (t, _) = model_of(book);
    let t = t.unwrap();
    assert_eq!(t["Вариативность СМ"], vec![json!({"_row": 8, "I": "ГПАТ"})]);
    assert_eq!(
        t["БД ОРЕХ сталь"][0]["E"],
        json!({"f": "'Вариативность СМ'!$I$8", "v": "ГПАТ"})
    );
}

#[test]
fn external_marker_inside_string_literal_is_not_external() {
    assert!(!catalog_import::report::is_external(r#""[1]"&A1"#));
    assert!(catalog_import::report::is_external(r#""a"&'[1]Лист'!A1"#));
    let (t, report) = model_of(Book::new().sheet(
        SHEET,
        sheet_xml(
            r#"<row r="1"><c r="A1" t="str"><f>"[1]"&amp;B1</f><v>[1]</v></c></row>"#,
            "",
        ),
    ));
    assert_eq!(t.unwrap()[SHEET][0]["A"]["f"], "\"[1]\"&B1");
    assert_eq!(report.external_refs.len(), 0);
}

#[test]
fn defined_name_pointing_to_external_workbook_is_treated_as_external() {
    let book = Book::new()
        .sheet(
            SHEET,
            sheet_xml(
                r#"<row r="1"><c r="A1"><f>Внешн+1</f><v>5</v></c></row>"#,
                "",
            ),
        )
        .defined_name("Внешн", "[1]Лист1!$A$1");
    let (t, report) = model_of(book);
    assert_eq!(t.unwrap()[SHEET][0]["A"], 5);
    assert_eq!(report.external_refs.len(), 1);
}

#[test]
fn formula_cell_carries_cached_typed_value() {
    let rows = rows_of(
        r#"<row r="2">
<c r="A2"><f>A1*2</f><v>80</v></c>
<c r="B2" t="str"><f>"x"&amp;"y"</f><v>xy</v></c>
<c r="C2" t="e"><f>1/0</f><v>#DIV/0!</v></c>
<c r="D2" t="b"><f>TRUE</f><v>0</v></c>
<c r="E2"><f>A2+1</f></c>
<c r="F2" t="str"><f>""</f><v></v></c>
</row>"#,
    );
    assert_eq!(
        rows[0],
        json!({"_row": 2,
            "A": {"f": "A1*2", "v": 80},
            "B": {"f": "\"x\"&\"y\"", "v": "xy"},
            "C": {"f": "1/0", "v": {"e": "#DIV/0!"}},
            "D": {"f": "TRUE", "v": false},
            "E": {"f": "A2+1", "v": null},
            "F": {"f": "\"\"", "v": ""}})
    );
}

#[test]
fn shared_formula_with_cross_sheet_and_absolute_refs_keeps_them() {
    let rows = rows_of(concat!(
        r#"<row r="1"><c r="C1"><f t="shared" ref="C1:C2" si="3">'3.1 Расчет САРЕХ "#,
        r#"ПАТ'!$C$5+Нормативы!B2+$A1</f><v>1</v></c></row>"#,
        "\n",
        r#"<row r="2"><c r="C2"><f t="shared" si="3"/><v>2</v></c></row>"#,
    ));
    assert_eq!(
        rows[1]["C"]["f"],
        "'3.1 Расчет САРЕХ ПАТ'!$C$5+Нормативы!B3+$A2"
    );
    assert_eq!(rows[1]["C"]["v"], 2);
}

#[test]
fn defined_name_is_substituted_by_reference() {
    let book = Book::new()
        .sheet(
            SHEET,
            sheet_xml(
                r#"<row r="1"><c r="A1"><f>Диаметр*2</f><v>2</v></c></row>"#,
                "",
            ),
        )
        .defined_name("Диаметр", "'2. Модель'!$C$26");
    let (t, _) = model_of(book);
    assert_eq!(
        t.unwrap()[SHEET][0]["A"],
        json!({"f": "'2. Модель'!$C$26*2", "v": 2})
    );
}

#[test]
fn sheet_scoped_names_do_not_leak_into_other_sheets() {
    let formula = || {
        sheet_xml(
            r#"<row r="1"><c r="A1"><f>Ставка*2</f><v>2</v></c></row>"#,
            "",
        )
    };
    let book = |with_global: bool| {
        let b = Book::new()
            .sheet("Лист А", formula())
            .sheet("Лист Б", formula())
            .local_defined_name(0, "Ставка", "'Лист А'!$C$1")
            .local_defined_name(1, "Ставка", "'Лист Б'!$C$1");
        if with_global {
            b.defined_name("Ставка", "'Лист А'!$Z$9")
        } else {
            b
        }
    };
    let run = |b: Book| {
        let dir = tempfile::tempdir().unwrap();
        let wb = xlsx::open(&b.write(dir.path())).unwrap();
        model::extract_sheets(&wb, &mut Report::default(), &["Лист А", "Лист Б"])
    };
    // Each sheet reads its own `Ставка`, global or not.
    for with_global in [false, true] {
        let t = run(book(with_global)).unwrap();
        assert_eq!(t["Лист А"][0]["A"]["f"], "'Лист А'!$C$1*2");
        assert_eq!(t["Лист Б"][0]["A"]["f"], "'Лист Б'!$C$1*2");
    }
    // A name that is local to another sheet is not defined here.
    let only_a = Book::new()
        .sheet("Лист А", formula())
        .sheet("Лист Б", formula())
        .local_defined_name(0, "Ставка", "'Лист А'!$C$1");
    assert!(matches!(
        run(only_a).unwrap_err(),
        ModelError::UnresolvedName { sheet, .. } if sheet == "Лист Б"
    ));
}

#[test]
fn defined_name_with_ref_error_used_in_formula_is_an_error() {
    let book = Book::new()
        .sheet(
            SHEET,
            sheet_xml(
                r#"<row r="4"><c r="B4"><f>Битое+1</f><v>2</v></c></row>"#,
                "",
            ),
        )
        .defined_name("Битое", "#REF!");
    let (t, _) = model_of(book);
    match t.unwrap_err() {
        ModelError::UnresolvedName { sheet, cell, name } => {
            assert_eq!(
                (sheet.as_str(), cell.as_str(), name.as_str()),
                (SHEET, "B4", "Битое")
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn external_reference_formula_becomes_cached_constant_and_is_reported() {
    let (t, report) = model_of(Book::new().sheet(
        SHEET,
        sheet_xml(
            concat!(
                r#"<row r="1"><c r="A1"><f>[1]Лист1!$A$1+B1</f><v>7</v></c><c r="B1" t="str">"#,
                r#"<f>[2]X!A1</f><v>текст</v></c><c r="C1"><f>[2]X!A2</f></c></row>"#,
            ),
            "",
        ),
    ));
    let row = &t.unwrap()[SHEET][0];
    assert_eq!(row["A"], 7);
    assert_eq!(row["B"], "текст");
    assert_eq!(row["C"], json!({"e": "#N/A"}));
    let cells: Vec<&str> = report
        .external_refs
        .iter()
        .map(|r| r.cell.as_str())
        .collect();
    assert_eq!(cells, ["A1", "B1", "C1"]);
    assert_eq!(report.external_refs[0].formula, "[1]Лист1!$A$1+B1");
}

/// `externalLink1.xml`: book [1], sheet `Укрупненные` with `F29 = 1896000`,
/// `G1 = "км"`, `H1 = -2.5`; sheet `Пусто` has an empty `A1`.
fn link_xml() -> String {
    format!(
        concat!(
            r#"<?xml version="1.0"?><externalLink xmlns="{}"><externalBook><sheetNames>"#,
            r#"<sheetName val="Укрупненные расценки"/><sheetName val="Пусто"/></sheetNames>"#,
            r#"<sheetDataSet><sheetData sheetId="0"><row r="29"><cell r="F29"><v>1896000</v>"#,
            r#"</cell></row><row r="1"><cell r="G1" t="str"><v>км</v></cell><cell r="H1"><v>"#,
            r#"-2.5</v></cell></row></sheetData><sheetData sheetId="1"><row r="1"><cell "#,
            r#"r="A1"/></row></sheetData></sheetDataSet></externalBook></externalLink>"#,
        ),
        support::NS
    )
}

#[test]
fn external_cell_mixed_with_local_references_stays_a_formula() {
    // Z234 of the real workbook: a rate from another workbook times local cells.
    let (t, report) = model_of(Book::new().external_link(link_xml()).sheet(
        SHEET,
        sheet_xml(
            concat!(
                r#"<row r="1"><c r="A1"><v>2</v></c><c r="B1"><f>'[1]Укрупненные "#,
                r#"расценки'!$F$29*A1</f><v>1896000</v></c><c r="C1"><f>"#,
                r#"[1]Укрупненные расценки!F29*A1+'[1]Укрупненные расценки'!H1</f><v>"#,
                r#"1</v></c></row>"#,
            ),
            "",
        ),
    ));
    let row = &t.unwrap()[SHEET][0];
    assert_eq!(row["B"], json!({"f": "1896000*A1", "v": 1_896_000}));
    assert_eq!(row["C"], json!({"f": "1896000*A1+(-2.5)", "v": 1}));
    assert_eq!(report.external_refs.len(), 2, "still reported as external");
}

#[test]
fn external_formulas_without_local_references_or_cache_stay_cached_values() {
    let (t, _) = model_of(Book::new().external_link(link_xml()).sheet(
        SHEET,
        sheet_xml(
            concat!(
                r#"<row r="1">"#,
                // Only external cells: the cached value.
                r#"<c r="A1"><f>'[1]Укрупненные расценки'!$F$29/100</f><v>18960</v></c>"#,
                // A range cannot be one literal.
                r#"<c r="B1"><f>SUM('[1]Укрупненные расценки'!$F$29:$F$30)*C1</f><v>5</v></c>"#,
                // No cached cell in the external workbook.
                r#"<c r="D1"><f>'[1]Укрупненные расценки'!$F$30*C1</f><v>6</v></c>"#,
                // Empty source cell (no `<v>`).
                r#"<c r="E1"><f>[1]Пусто!A1*C1</f><v>7</v></c>"#,
                // Unknown book.
                r#"<c r="F1"><f>[9]X!A1*C1</f><v>8</v></c>"#,
                r#"<c r="C1"><v>1</v></c></row>"#
            ),
            "",
        ),
    ));
    let row = &t.unwrap()[SHEET][0];
    assert_eq!(row["A"], 18960);
    assert_eq!(row["B"], 5);
    assert_eq!(row["D"], 6);
    assert_eq!(row["E"], 7);
    assert_eq!(row["F"], 8);
}

#[test]
fn unsupported_function_fails_import_with_cell_address() {
    let (t, _) = model_of(Book::new().sheet(
        SHEET,
        sheet_xml(
            r#"<row r="2"><c r="B2"><f>LOG(A1)</f><v>1</v></c></row>"#,
            "",
        ),
    ));
    match t.unwrap_err() {
        ModelError::Unsupported {
            sheet,
            cell,
            function,
        } => {
            assert_eq!(
                (sheet.as_str(), cell.as_str(), function.as_str()),
                (SHEET, "B2", "LOG")
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn syntax_error_fails_import_with_cell_address() {
    let (t, _) = model_of(Book::new().sheet(
        SHEET,
        sheet_xml(r#"<row r="3"><c r="C3"><f>SUM(</f><v>1</v></c></row>"#, ""),
    ));
    assert!(matches!(
        t.unwrap_err(),
        ModelError::Syntax { cell, .. } if cell == "C3"
    ));
}

#[test]
fn ref_error_literal_inside_formula_is_kept_as_error_expression() {
    let c = cell_of(
        r#"<row r="40"><c r="BF40"><f>BF39-SUM(#REF!)</f><v>5</v></c></row>"#,
        "BF",
    );
    assert_eq!(c, json!({"f": "BF39-SUM(#REF!)", "v": 5}));
}

#[test]
fn empty_cells_are_omitted() {
    let rows = rows_of(concat!(
        r#"<row r="1"><c r="A1" s="1"/><c r="B1"><v>2</v></c><c r="C1" t="inlineStr"><is>"#,
        r#"<t></t></is></c></row><row r="2"><c r="A2"/></row>"#,
    ));
    assert_eq!(rows, vec![json!({"_row": 1, "B": 2})]);
}

#[test]
fn missing_required_sheet_is_an_error() {
    let book = Book::new().sheet(SHEET, sheet_xml("", ""));
    let (_dir, wb) = open(&book);
    let mut report = Report::default();
    match model::extract(&wb, &mut report).unwrap_err() {
        ModelError::Xlsx(XlsxError::SheetNotFound(name)) => assert_eq!(name, "0. Инструкция"),
        other => panic!("{other:?}"),
    }
    // A padded book has every required sheet.
    let (_dir, wb) = open(&book.pad_model_sheets());
    let t = model::extract(&wb, &mut report).unwrap();
    assert_eq!(t.len(), MODEL_SHEETS.len());
}

// --- binding / results -----------------------------------------------------

const GREEN: u32 = 1;
const YELLOW: u32 = 2;

fn binding_book() -> Book {
    const COLS: [&str; 10] = ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"];
    let years: Vec<String> = COLS
        .iter()
        .enumerate()
        .map(|(i, c)| txt(&format!("{c}20"), 0, &format!("{} год", i + 1)))
        .collect();
    let shares: Vec<String> = COLS
        .iter()
        .map(|c| num(&format!("{c}21"), GREEN, "0.1"))
        .collect();
    let triple = |r: u32, c: String, d: String| {
        row(
            r,
            &[
                num(&format!("A{r}"), 0, &r.to_string()),
                txt(&format!("B{r}"), 0, "Тройка"),
                c,
                d,
                format!(r#"<c r="E{r}"><f>IF(C{r}&lt;&gt;D{r},D{r},C{r})</f><v>1</v></c>"#),
            ],
        )
    };
    let rows = [
        row(6, &[txt("P6", GREEN, "ввод")]),
        row(8, &[txt("P8", YELLOW, "справочник")]),
        row(15, &[txt("A15", 0, "1. ГРУППА")]),
        row(
            17,
            &[
                num("A17", 0, "1"),
                txt("B17", 0, "Ввод"),
                num("C17", GREEN, "40"),
            ],
        ),
        row(
            18,
            &[
                num("A18", 0, "2"),
                txt("B18", 0, "Справка"),
                txt("C18", YELLOW, "текст"),
            ],
        ),
        triple(19, txt("C19", YELLOW, "А"), txt("D19", GREEN, "Б")),
        row(
            20,
            &[num("A20", 0, "4"), txt("B20", 0, "Серия")]
                .into_iter()
                .chain(years)
                .collect::<Vec<_>>(),
        ),
        row(21, &shares),
        triple(22, num("C22", YELLOW, "5"), num("D22", GREEN, "5")),
    ]
    .concat();
    Book::new()
        .sheet(SHEET, sheet_xml(&rows, ""))
        .styles(styles_xml(&["FFCCFFCC", "FFFFFFCC"], &[0, 2, 3]))
}

#[test]
fn binding_table_maps_fields_to_cells_with_types() {
    let (_dir, wb) = open(&binding_book());
    let mut report = Report::default();
    let (_schema, bindings) = form_schema::extract_with_bindings(&wb, &mut report).unwrap();
    let t = binding::tables(&bindings);
    let by_id: BTreeMap<&str, &Value> = t["__binding"]
        .iter()
        .map(|r| (r["id"].as_str().unwrap(), r))
        .collect();
    assert_eq!(by_id.len(), 5);
    assert_eq!(
        *by_id["p17"],
        json!({"id":"p17","mode":"input","type":"number","set":"C17","effective":"C17"})
    );
    assert_eq!(
        *by_id["p18"],
        json!({"id":"p18","mode":"reference","effective":"C18"})
    );
    assert_eq!(
        *by_id["p19"],
        json!({
            "id":"p19",
            "mode":"override",
            "type":"text",
            "set":"D19",
            "default":"C19",
            "effective":"E19"
        })
    );
    assert_eq!(by_id["p22"]["type"], "number");
    let cols = ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"];
    let series: Vec<String> = cols.iter().map(|c| format!("{c}21")).collect();
    assert_eq!(
        *by_id["p20"],
        json!({"id":"p20","mode":"series","type":"number","set":series,"effective":series})
    );
}

#[test]
fn results_table_has_all_ten_keys_for_both_variants() {
    let t = binding::tables(&[]);
    let rows = &t["__results"];
    let got: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|r| {
            (
                r["key"].as_str().unwrap(),
                r["pat"].as_str().unwrap(),
                r["steel"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("capex", "H5", "K5"),
            ("capex_smr", "I5", "L5"),
            ("capex_mtr", "J5", "M5"),
            ("opex", "H6", "K6"),
            ("other_expenses", "H7", "K7"),
            ("other_income", "H8", "K8"),
            ("taxes", "H9", "K9"),
            ("profit_payments", "H10", "K10"),
            ("lcc", "H11", "K11"),
            ("lcc_d", "H12", "K12"),
        ]
    );
    assert_eq!(t["__binding"].len(), 0);
}

#[test]
fn model_includes_instruction_and_passport_sheets() {
    let book = Book::new()
        .sheet(
            "0. Инструкция",
            sheet_xml(
                concat!(
                    r#"<row r="2"><c r="B2"><f>'1. Паспорт'!B3+1</f><v>8</v></c><c r="C2"><f>"#,
                    r#"'2. Модель'!A1</f><v>3</v></c></row>"#,
                ),
                "",
            ),
        )
        .sheet(
            "1. Паспорт",
            sheet_xml(
                r#"<row r="3"><c r="B3"><f>'2. Модель'!A1+4</f><v>7</v></c><c r="D3"/></row>"#,
                "",
            ),
        )
        .sheet(
            SHEET,
            sheet_xml(r#"<row r="1"><c r="A1"><v>3</v></c></row>"#, ""),
        );
    let (t, _) = model_of(book);
    let t = t.unwrap();
    assert_eq!(t.len(), 24);
    assert_eq!(MODEL_SHEETS[..2], ["0. Инструкция", "1. Паспорт"]);
    assert_eq!(
        t["0. Инструкция"][0]["B"],
        json!({"f": "'1. Паспорт'!B3+1", "v": 8})
    );
    // Style-only empty cells are not imported.
    assert_eq!(
        t["1. Паспорт"],
        vec![json!({"_row": 3, "B": {"f": "'2. Модель'!A1+4", "v": 7}})]
    );
}
