#![allow(clippy::unwrap_used)]

#[allow(clippy::too_many_lines)] // why: shared test workbook builder
mod support;

use catalog_import::{form_schema, report::Report, xlsx};
use serde_json::{Value, json};
use support::{Book, num, row, sheet_xml, styles_xml, txt};

fn formula(address: &str, style: u32, expression: &str) -> String {
    format!(r#"<c r="{address}" s="{style}" t="str"><f>{expression}</f><v>старый текст</v></c>"#)
}

fn field(number: u32, extra: &[String]) -> String {
    let mut cells = vec![
        num(&format!("A{number}"), 0, "1"),
        txt(&format!("B{number}"), 0, "Поле"),
        txt(&format!("C{number}"), 1, "Газ"),
    ];
    cells.extend_from_slice(extra);
    row(number, &cells)
}

#[allow(clippy::too_many_lines)] // why: the fixture keeps its workbook and expectations together
fn schema(replacement: Option<(&str, &str)>) -> Value {
    fixture(replacement, None)
}

#[allow(clippy::too_many_lines)] // why: the fixture keeps its workbook and expectations together
fn fixture(replacement: Option<(&str, &str)>, price_replacement: Option<(&str, &str)>) -> Value {
    let legend = row(6, &[txt("P6", 1, "input")]) + &row(8, &[txt("P8", 2, "reference")]);
    let mut model = legend
        + &field(16, &[])
        + &field(
            22,
            &[formula(
                "G22",
                0,
                r#"CONCATENATE("Ограничения: ",VLOOKUP(C22,Нормативы!$B$30:$G$34,4,0))"#,
            )],
        )
        + &row(
            23,
            &[
                num("A23", 0, "2"),
                txt("B23", 0, "Описание среды"),
                formula("C23", 2, "VLOOKUP($C$22,Нормативы!$B$30:$D$34,2,0)"),
            ],
        )
        + &row(
            24,
            &[
                num("A24", 0, "2"),
                txt("B24", 0, "Температура"),
                formula("C24", 2, "VLOOKUP($C$22,Нормативы!$B$30:$D$34,3,0)"),
                formula("G24", 0, r#"IF(RIGHT(C24,1)="*","Другая температура","")"#),
            ],
        )
        + &field(30, &[formula("G30", 0, r#"IF(C30="зимний","Зима","")"#)])
        + &field(
            32,
            &[
                formula("G32", 0, r#"IF(Сероводород="до 1%",X32,Y32)"#),
                txt("X32", 0, "До"),
                txt("Y32", 0, "Свыше"),
            ],
        )
        + &row(
            55,
            &[
                num("A55", 0, "1"),
                txt("B55", 0, "Труба"),
                formula("C55", 2, "'БД САРЕХ Сталь'!F143"),
            ],
        )
        + &field(56, &[txt("G56", 0, "В соответствии с методикой")])
        + &field(75, &[formula("G75", 0, r#""http://example.local""#)])
        + &field(81, &[formula("G81", 0, "'Ценовые предпосылки'!$D$11")])
        + &field(82, &[formula("G82", 0, "'Ценовые предпосылки'!$D$11")])
        + &field(83, &[formula("G83", 0, "'Ценовые предпосылки'!$D$13")])
        + &row(
            113,
            &[
                num("A113", 0, "1"),
                txt("B113", 0, "Год ПАТ"),
                num("C113", 1, "35"),
            ],
        )
        + &row(
            126,
            &[
                num("A126", 0, "1"),
                txt("B126", 0, "Год стали"),
                num("C126", 1, "35"),
            ],
        );
    for (r, expression) in [
        (81, "'Ценовые предпосылки'!$E$11"),
        (82, "'Ценовые предпосылки'!$E$12"),
        (
            83,
            "IF('Ценовые предпосылки'!$E$14>0,'Ценовые предпосылки'!$E$14,'Ценовые предпосылки'!$E$13)",
        ),
    ] {
        model = model.replace(
            &txt(&format!("C{r}"), 1, "Газ"),
            &formula(&format!("C{r}"), 1, expression),
        );
    }
    if let Some((from, to)) = replacement {
        assert!(model.contains(from));
        model = model.replace(from, to);
    }
    let validations = r#"<dataValidations count="4">
<dataValidation type="list" sqref="C16"><formula1>"Регион 1,Регион 2"</formula1></dataValidation>
<dataValidation type="list" sqref="C22"><formula1>"Нефть / Газ,Нефть,Газ,Вода,Вода / Техн."</formula1></dataValidation>
<dataValidation type="list" sqref="C30"><formula1>"летний,зимний"</formula1></dataValidation>
<dataValidation type="list" sqref="C32"><formula1>"до 1%,от 1% до 6%"</formula1></dataValidation>
</dataValidations><extLst><ext uri="test"><x14:dataValidations xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main" count="2"><x14:dataValidation type="list"><x14:formula1><xm:f>Нормативы!$B$235:$B$269</xm:f></x14:formula1><xm:sqref>C113:E113</xm:sqref></x14:dataValidation><x14:dataValidation type="list"><x14:formula1><xm:f>Нормативы!$B$235:$B$269</xm:f></x14:formula1><xm:sqref>C126:E126</xm:sqref></x14:dataValidation></x14:dataValidations></ext></extLst>"#;
    let mut norms = row(
        30,
        &[
            txt("B30", 0, "Нефть / Газ"),
            txt("C30", 0, "Описание смеси"),
            txt("D30", 0, "до 80°C *"),
            txt("E30", 0, "Смесь"),
        ],
    ) + &row(
        31,
        &[
            txt("B31", 0, "Нефть"),
            txt("C31", 0, "Описание нефти"),
            txt("D31", 0, "до 60°C"),
            txt("E31", 0, "Нефть"),
        ],
    ) + &row(
        32,
        &[
            txt("B32", 0, "Газ"),
            txt("C32", 0, "Описание газа"),
            txt("D32", 0, "до 60°C"),
            txt("E32", 0, "Газ"),
        ],
    ) + &row(
        33,
        &[
            txt("B33", 0, "Вода"),
            txt("C33", 0, "Описание воды"),
            txt("D33", 0, "до 80°C *"),
            txt("E33", 0, "Вода"),
        ],
    ) + &row(
        34,
        &[
            txt("B34", 0, "Вода / Техн."),
            txt("C34", 0, "Описание технической воды"),
            txt("D34", 0, "до 80°C *"),
            txt("E34", 0, "Техн."),
        ],
    ) + &row(123, &[num("K123", 0, "10")])
        + &row(124, &[txt("B124", 0, "Регион 1"), num("K124", 0, "5")])
        + &row(125, &[txt("B125", 0, "Регион 2"), num("K125", 0, "9")])
        + &row(
            136,
            &[formula(
                "K136",
                0,
                "VLOOKUP('2. Модель'!$C$16,Нормативы!$B$124:$K$135,Нормативы!K123,0)",
            )],
        );
    for year in 1..=35 {
        let r = year + 234;
        norms.push_str(&row(r, &[num(&format!("B{r}"), 0, &year.to_string())]));
    }
    let capex = row(
        143,
        &[
            txt("F143", 0, "57х6"),
            txt("J143", 0, "Описание 1"),
            txt("N143", 0, "Описание 2"),
        ],
    );
    let mut prices = row(
        7,
        &[
            formula("E7", 0, "'2. Модель'!$C$16"),
            txt("F7", 0, "Регион 1"),
            txt("G7", 0, "Регион 2"),
        ],
    ) + &row(
        8,
        &[
            num("B8", 0, "2"),
            formula("E8", 0, "HLOOKUP($E$7,$F$7:$Q$33,B8,0)"),
            txt("F8", 0, "Источник 1"),
            txt("G8", 0, "Источник 2"),
        ],
    ) + &row(
        11,
        &[
            num("B11", 0, "5"),
            formula("D11", 0, "$E$8"),
            formula("E11", 0, "HLOOKUP($E$7,$F$7:$Q$33,B11,0)"),
        ],
    ) + &row(
        12,
        &[
            num("B12", 0, "6"),
            formula("D12", 0, "$E$8"),
            formula("E12", 0, "HLOOKUP($E$7,$F$7:$Q$33,B12,0)"),
        ],
    ) + &row(
        13,
        &[
            num("B13", 0, "7"),
            formula("D13", 0, "$E$8"),
            formula("E13", 0, "HLOOKUP($E$7,$F$7:$Q$33,B13,0)"),
        ],
    ) + &row(
        14,
        &[
            num("B14", 0, "8"),
            formula("E14", 0, "HLOOKUP($E$7,$F$7:$Q$33,B14,0)"),
        ],
    );
    if let Some((from, to)) = price_replacement {
        assert!(prices.contains(from));
        prices = prices.replace(from, to);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet("2. Модель", sheet_xml(&model, validations))
        .sheet("Нормативы", sheet_xml(&norms, ""))
        .sheet("БД САРЕХ Сталь", sheet_xml(&capex, ""))
        .sheet("Ценовые предпосылки", sheet_xml(&prices, ""))
        .sheet("Данные", sheet_xml("", ""))
        .styles(styles_xml(&["FFCCFFCC", "FFFFFFCC"], &[0, 2, 3]))
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    form_schema::extract(&wb, &mut Report::default()).unwrap()
}

#[test]
fn price_index_hints_follow_the_selected_region() {
    let schema = schema(None);
    for id in ["p81", "p82", "p83"] {
        assert_eq!(
            get(&schema, id)["hint_by"],
            json!({
                "depends_on": "p16",
                "map": {"Регион 1": "Источник 1", "Регион 2": "Источник 2"}
            }),
            "{id}"
        );
    }
}

#[test]
fn both_decommission_years_use_extended_excel_list_of_one_to_thirty_five() {
    let schema = schema(None);
    let options: Vec<_> = (1..=35).map(|n| n.to_string()).collect();
    for id in ["p113", "p126"] {
        assert_eq!(get(&schema, id)["kind"], "select", "{id}");
        assert_eq!(get(&schema, id)["options"], json!(options), "{id}");
        assert_eq!(get(&schema, id)["initial"], "35", "{id}");
    }
}

#[test]
fn price_index_hints_never_reveal_unsafe_or_wrong_sources() {
    for unsafe_text in [
        "http://inside.local/path",
        "file:///srv/internal/index-source.pdf",
        "Источник: /srv/internal/index-source.pdf",
        "Источник:/srv/internal/index-source.pdf",
        "private/index-source.pdf",
        "private\\index-source.pdf",
        "folder/subfolder/private-file",
        "внутренние/индекс.pdf",
        "FTP://inside.example/index.pdf",
        "smb://inside.example/share",
        "//server/share",
        "urn:private-identifier",
        "~/private/index-source.pdf",
        "Сервер 10.0.0.12",
        "Сервер intranet.example",
        "Адрес 2001:db8::1",
        "mailto:operator@inside.example",
        "C:\\private\\index-source.pdf",
        "\\\\server\\share\\index-source.pdf",
        "Данные",
        "/private/model.xlsx",
        "См. лист нОрМаТиВы",
        "См. лист дАнНыЕ",
        "См. Данные",
    ] {
        let bad = txt("F8", 0, unsafe_text);
        let good = txt("F8", 0, "Источник 1");
        let schema = fixture(None, Some((&good, &bad)));
        for id in ["p81", "p82", "p83"] {
            assert!(
                get(&schema, id)["hint_by"]["map"]["Регион 1"].is_null(),
                "{id}"
            );
            assert_eq!(get(&schema, id)["hint_by"]["map"]["Регион 2"], "Источник 2");
        }
    }
    for public_text in ["Данные Газпром нефти", "ДАННЫЕ ГАЗПРОМ НЕФТИ"]
    {
        let normal = txt("F8", 0, public_text);
        let old = txt("F8", 0, "Источник 1");
        let ordinary_data = fixture(None, Some((&old, &normal)));
        assert_eq!(
            get(&ordinary_data, "p81")["hint_by"]["map"]["Регион 1"],
            public_text
        );
    }
    let public_text = "Письмо Минстроя России от 22 июня 2026 г. № 37404-ИФ/09";
    let normal = txt("F8", 0, public_text);
    let old = txt("F8", 0, "Источник 1");
    let ordinary_letter = fixture(None, Some((&old, &normal)));
    assert_eq!(
        get(&ordinary_letter, "p81")["hint_by"]["map"]["Регион 1"],
        public_text
    );
    let altered = schema(Some((
        "'Ценовые предпосылки'!$D$11",
        "'Ценовые предпосылки'!$D$12",
    )));
    assert!(get(&altered, "p81")["hint_by"].is_null());
    assert!(get(&altered, "p82")["hint_by"].is_null());
    assert_eq!(
        get(&altered, "p83")["hint_by"]["map"]["Регион 2"],
        "Источник 2"
    );

    let duplicate = fixture(
        None,
        Some((&txt("G7", 0, "Регион 2"), &txt("G7", 0, "Регион 1"))),
    );
    assert!(get(&duplicate, "p81")["hint_by"]["map"]["Регион 1"].is_null());
    let bad_lookup = fixture(None, Some(("'2. Модель'!$C$16", "'2. Модель'!$C$17")));
    assert!(get(&bad_lookup, "p81")["hint_by"].is_null());
}

#[test]
fn p75_exposes_only_formula_literal_before_calculation() {
    let schema = schema(Some((
        r#""http://example.local""#,
        r#"CONCATENATE(Нормативы!$G$136,": ",VLOOKUP('2. Модель'!$C$55,'БД САРЕХ Сталь'!$F$143:$AP$143,Нормативы!$K$136,0),". Остаток")"#,
    )));
    assert_eq!(get(&schema, "p75")["hint"], "Остаток");
    assert!(get(&schema, "p75")["hint_by"].is_null());
}

#[test]
fn p75_static_hint_never_exposes_a_hidden_sheet_name() {
    let schema = schema(Some((
        r#""http://example.local""#,
        r#"CONCATENATE(Нормативы!$G$136,": ",VLOOKUP('2. Модель'!$C$55,'БД САРЕХ Сталь'!$F$143:$AP$143,Нормативы!$K$136,0),". См. Данные")"#,
    )));
    assert_eq!(get(&schema, "p75")["hint"], "");
    assert_ne!(get(&schema, "p75")["hint_static"], true);
}

#[test]
fn reference_values_follow_medium_for_all_workbook_options() {
    let schema = schema(None);
    assert_eq!(
        get(&schema, "p23")["value_by"],
        json!({
            "depends_on": "p22", "map": {
                "Нефть / Газ": "Описание смеси", "Нефть": "Описание нефти",
                "Газ": "Описание газа", "Вода": "Описание воды",
                "Вода / Техн.": "Описание технической воды"
            }
        })
    );
    assert_eq!(
        get(&schema, "p24")["value_by"],
        json!({
            "depends_on": "p22", "map": {
                "Нефть / Газ": "до 80°C *", "Нефть": "до 60°C", "Газ": "до 60°C",
                "Вода": "до 80°C *", "Вода / Техн.": "до 80°C *"
            }
        })
    );
    assert!(get(&schema, "p24")["value_by"]["map"]["Неизвестно"].is_null());
}

#[test]
fn unsupported_reference_formulas_do_not_publish_maps() {
    for (id, original, replacement) in [
        (
            "p23",
            "VLOOKUP($C$22,Нормативы!$B$30:$D$34,2,0)",
            "VLOOKUP($C$22,Нормативы!$B$30:$D$34,3,0)",
        ),
        (
            "p24",
            "VLOOKUP($C$22,Нормативы!$B$30:$D$34,3,0)",
            "VLOOKUP($C$22,Нормативы!$B$30:$D$34,2,0)",
        ),
    ] {
        let schema = schema(Some((original, replacement)));
        assert!(get(&schema, id)["value_by"].is_null(), "{id}");
    }
}

fn get<'a>(schema: &'a Value, id: &str) -> &'a Value {
    schema["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
        .unwrap()
}

#[test]
fn dependent_hints_come_from_formulas_and_public_workbook_data() {
    let schema = schema(None);
    assert_eq!(
        get(&schema, "p22")["hint_by"],
        json!({
        "depends_on": "p22", "map": {
            "Нефть / Газ": "Ограничения: Смесь", "Нефть": "Ограничения: Нефть",
            "Газ": "Ограничения: Газ", "Вода": "Ограничения: Вода", "Вода / Техн.": "Ограничения: Техн."
        }
        })
    );
    assert_eq!(
        get(&schema, "p24")["hint_by"]["map"],
        json!({"Нефть / Газ": "Другая температура", "Нефть": "", "Газ": "",
               "Вода": "Другая температура", "Вода / Техн.": "Другая температура"})
    );
    assert_eq!(
        get(&schema, "p30")["hint_by"]["map"],
        json!({"летний": "", "зимний": "Зима"})
    );
    assert_eq!(
        get(&schema, "p32")["hint_by"]["map"],
        json!({"до 1%": "До", "от 1% до 6%": "Свыше"})
    );
    for id in ["p22", "p24", "p30", "p32", "p56", "p75"] {
        assert_eq!(get(&schema, id)["hint"], "");
    }
}

#[test]
fn unsupported_formula_variants_do_not_publish_hints() {
    for (id, original, altered) in [
        (
            "p22",
            r#"CONCATENATE("Ограничения: ",VLOOKUP(C22,Нормативы!$B$30:$G$34,4,0))"#,
            r#"CONCATENATE("Ограничения: ",VLOOKUP(C22,Нормативы!$B$30:$G$34,4,0),"дополнение")"#,
        ),
        (
            "p24",
            r#"IF(RIGHT(C24,1)="*","Другая температура","")"#,
            r#"IF(RIGHT(C24,1)="*","Другая температура","другая ветвь")"#,
        ),
        (
            "p32",
            r#"IF(Сероводород="до 1%",X32,Y32)"#,
            r#"IF(Сероводород="до 1%",Y32,X32)"#,
        ),
        (
            "p30",
            r#"IF(C30="зимний","Зима","")"#,
            r#"IF(C30="зимний","Зима","","дополнение")"#,
        ),
    ] {
        let schema = schema(Some((original, altered)));
        assert!(get(&schema, id)["hint_by"].is_null(), "{id}");
        assert_eq!(get(&schema, id)["hint"], "", "{id}");
    }
}
