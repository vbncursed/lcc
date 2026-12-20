//! Excel export on the mini model and a hand-built template.
#![allow(clippy::unwrap_used, clippy::float_cmp)]
#![allow(clippy::cognitive_complexity, clippy::excessive_nesting)] // why: test code

mod common;

use calc::{
    export::scan_forbidden,
    model::{CalcFailure, CalcModel},
};
use common::{
    MAIN,
    export::{
        INSTR, PASS, REMOVED, model, model_with_patched_part, tables, tables_with, template,
        zip_with,
    },
    params,
    xlsx_read::{Parts, Val, cells, read_package, shared_strings},
};
use serde_json::json;

const S_INSTR: &str = "xl/worksheets/sheet1.xml";
const S_PASS: &str = "xl/worksheets/sheet2.xml";
const S_MAIN: &str = "xl/worksheets/sheet4.xml";

fn export(pairs: &[(&str, serde_json::Value)]) -> Parts {
    read_package(&model().export(&params(pairs)).unwrap())
}

#[test]
fn fixed_p88_controls_calculation_and_export() {
    use calc::model::FieldValue;
    let mut tables = common::export::tables_for(&template());
    let binding = tables
        .get_mut("__binding")
        .unwrap()
        .iter_mut()
        .find(|row| row["id"] == "p26")
        .unwrap();
    binding["id"] = json!("p88");
    let model = CalcModel::from_tables(&tables).unwrap();
    for input in [params(&[]), params(&[("p88", json!("С учетом ДТ"))])] {
        let result = model.calculate(&input).unwrap();
        assert_eq!(
            result.fields["p88"].effective,
            Some(FieldValue::one("Без учета ДТ"))
        );
        let (bytes, fields) = model.export_with_fields(&input).unwrap();
        assert_eq!(
            fields["p88"].effective,
            Some(FieldValue::one("Без учета ДТ"))
        );
        let parts = read_package(&bytes);
        assert_eq!(val(&parts, S_MAIN, "C26"), Val::Text("Без учета ДТ".into()));
        assert_eq!(
            val(&parts, S_MAIN, "C17"),
            Val::Text("Без учета ДТ!".into())
        );
    }
}

#[test]
fn calculated_p75_hint_uses_current_values_without_capex_prefix() {
    let mut tables = common::export::tables_for(&template());
    tables.get_mut(MAIN).unwrap().push(json!({"_row":75,"C":1,"G":{"f":"\"Удельная стоимость за км для региона (по данным ИТ САРЕХ http://srv.local/a): \"&C26","v":null}}));
    tables
        .get_mut("__binding")
        .unwrap()
        .push(json!({"id":"p75","mode":"input","type":"number","set":"C75","effective":"C75"}));
    let result = CalcModel::from_tables(&tables)
        .unwrap()
        .calculate(&params(&[("p26", json!("Юг"))]))
        .unwrap();
    let fields = calc::convert::fields_to_struct(&result.fields);
    let Some(prost_types::value::Kind::StructValue(p75)) = &fields.fields["p75"].kind else {
        panic!("expected struct")
    };
    assert_eq!(
        p75.fields["hint"].kind,
        Some(prost_types::value::Kind::StringValue("Юг".into()))
    );
}

#[test]
fn calculated_p75_hint_does_not_expose_removed_sheet_name() {
    let mut tables = common::export::tables_for(&template());
    tables.get_mut(MAIN).unwrap().push(json!({"_row":75,"C":1,"G":{"f":"\"Удельная стоимость (по данным ИТ САРЕХ): \"&C26","v":null}}));
    tables
        .get_mut("__binding")
        .unwrap()
        .push(json!({"id":"p75","mode":"input","type":"number","set":"C75","effective":"C75"}));
    let result = CalcModel::from_tables(&tables)
        .unwrap()
        .calculate(&params(&[("p26", json!("Данные"))]))
        .unwrap();
    let fields = calc::convert::fields_to_struct(&result.fields);
    let Some(prost_types::value::Kind::StructValue(p75)) = &fields.fields["p75"].kind else {
        panic!("expected struct")
    };
    assert!(!p75.fields.contains_key("hint"));
}

#[test]
fn calculated_p75_hint_is_omitted_without_template_rules() {
    let mut tables = common::mini_tables_with("E37");
    tables.get_mut(MAIN).unwrap().push(
        json!({"_row":75,"C":1,"G":{"f":"\"Описание (по данным ИТ САРЕХ): безопасно\"","v":null}}),
    );
    tables
        .get_mut("__binding")
        .unwrap()
        .push(json!({"id":"p75","mode":"input","type":"number","set":"C75","effective":"C75"}));
    let result = CalcModel::from_tables(&tables)
        .unwrap()
        .calculate(&params(&[]))
        .unwrap();
    let fields = calc::convert::fields_to_struct(&result.fields);
    let Some(prost_types::value::Kind::StructValue(p75)) = &fields.fields["p75"].kind else {
        panic!("expected struct")
    };
    assert!(!p75.fields.contains_key("hint"));
}

#[test]
fn calculated_p75_hint_preserves_safe_text_without_attribution_prefix() {
    let mut tables = common::export::tables_for(&template());
    tables
        .get_mut(MAIN)
        .unwrap()
        .push(json!({"_row":75,"C":1,"G":{"f":"\"Описание без удаляемой приписки\"","v":null}}));
    tables
        .get_mut("__binding")
        .unwrap()
        .push(json!({"id":"p75","mode":"input","type":"number","set":"C75","effective":"C75"}));
    let result = CalcModel::from_tables(&tables)
        .unwrap()
        .calculate(&params(&[]))
        .unwrap();
    let fields = calc::convert::fields_to_struct(&result.fields);
    let Some(prost_types::value::Kind::StructValue(p75)) = &fields.fields["p75"].kind else {
        panic!("expected struct")
    };
    assert_eq!(
        p75.fields["hint"].kind,
        Some(prost_types::value::Kind::StringValue(
            "Описание без удаляемой приписки".into()
        ))
    );
}

#[test]
fn export_cleans_attribution_in_unchanged_legacy_text_cells() {
    let mut old = template();
    let shared = "xl/sharedStrings.xml";
    let text = String::from_utf8(old.parts[shared].clone()).unwrap();
    old.parts.insert(
        shared.into(),
        text.replace(
            "Инструкция",
            "Описание (по данным ИТ САРЕХ http://srv.local/a): текст",
        )
        .into_bytes(),
    );
    let text = String::from_utf8(old.parts[S_MAIN].clone()).unwrap();
    old.parts.insert(
        S_MAIN.into(),
        text.replace("Север", "Текст (по данным ИТ САРЕХ http://srv.local/a)")
            .into_bytes(),
    );
    let m = CalcModel::from_tables(&common::export::tables_for(&old)).unwrap();
    let parts = read_package(&m.export(&params(&[])).unwrap());
    assert_eq!(
        val(&parts, S_INSTR, "A1"),
        Val::Text("Описание: текст".into())
    );
    assert_eq!(val(&parts, S_MAIN, "C26"), Val::Text("Текст".into()));
}

#[test]
fn export_cleans_attribution_split_across_rich_text_runs() {
    let mut old = template();
    let shared = "xl/sharedStrings.xml";
    let text = String::from_utf8(old.parts[shared].clone()).unwrap();
    let runs =
        "<r><t>Описание (по данным ИТ </t></r><r><t>САРЕХ http://srv.local/a): текст</t></r>";
    old.parts.insert(
        shared.into(),
        text.replace("<t>Инструкция</t>", runs).into_bytes(),
    );
    let m = CalcModel::from_tables(&common::export::tables_for(&old)).unwrap();
    let parts = read_package(&m.export(&params(&[])).unwrap());
    assert_eq!(
        val(&parts, S_INSTR, "A1"),
        Val::Text("Описание: текст".into())
    );
}

fn val(parts: &Parts, sheet: &str, addr: &str) -> Val {
    let sst = shared_strings(parts);
    cells(parts, sheet)[addr].value(&sst)
}

#[test]
fn export_sets_user_inputs_into_input_cells() {
    let series: Vec<_> = (0..10).map(|i| json!(format!("{}.5", i + 20))).collect();
    let parts = export(&[
        ("p25", json!("3.5")),
        ("p26", json!("Юг")),
        ("p37", json!("7")),
        ("p50", json!(series)),
    ]);
    let main = cells(&parts, S_MAIN);
    let sst = shared_strings(&parts);
    assert_eq!(main["C25"].value(&sst), Val::Num(3.5));
    assert_eq!(main["C25"].style.as_deref(), Some("4"), "style survives");
    assert_eq!(main["C26"].value(&sst), Val::Text("Юг".into()));
    assert_eq!(main["D37"].value(&sst), Val::Num(7.0));
    assert_eq!(main["D37"].style.as_deref(), Some("5"));
    assert_eq!(main["C50"].value(&sst), Val::Num(20.5));
    assert_eq!(main["L50"].value(&sst), Val::Num(29.5));
    // Without params the template's own values stay.
    let own = export(&[]);
    assert_eq!(val(&own, S_MAIN, "C25"), Val::Num(10.0));
    assert_eq!(val(&own, S_MAIN, "D37"), Val::Empty);
    assert_eq!(val(&own, S_MAIN, "C50"), Val::Num(1.0));
}

#[test]
fn export_snapshot_tracks_defaults_overrides_and_series() {
    use calc::model::FieldValue;
    let model = model();
    let (_, defaults) = model.export_with_fields(&params(&[])).unwrap();
    assert_eq!(defaults["p25"].effective, Some(FieldValue::one("10")));
    let values: Vec<_> = (0..10).map(|i| (i + 20).to_string()).collect();
    let (_, fields) = model
        .export_with_fields(&params(&[("p25", json!("3.5")), ("p50", json!(values))]))
        .unwrap();
    assert_eq!(fields["p25"].effective, Some(FieldValue::one("3.5")));
    assert_eq!(fields["p50"].effective, Some(FieldValue::Many(values)));
}

#[test]
fn export_snapshot_matches_default_and_cleaned_derived_workbook_values() {
    use calc::model::FieldValue;
    let mut clean_template = template();
    let raw = "до http://srv.local/x после";
    let clean = clean_template.scrub_text(raw).into_owned();
    let xml = String::from_utf8(clean_template.parts[S_MAIN].clone()).unwrap();
    clean_template
        .parts
        .insert(S_MAIN.into(), xml.replace("Север", &clean).into_bytes());
    let mut tables = common::export::tables_for(&clean_template);
    let row = tables
        .get_mut(MAIN)
        .unwrap()
        .iter_mut()
        .find(|row| row["_row"] == 26)
        .unwrap();
    row["C"] = json!(raw);
    let model = CalcModel::from_tables(&tables).unwrap();
    let (bytes, fields) = model.export_with_fields(&params(&[])).unwrap();
    let parts = read_package(&bytes);
    assert_eq!(val(&parts, S_MAIN, "C26"), Val::Text(clean.clone()));
    let Val::Text(derived) = val(&parts, S_MAIN, "C17") else {
        panic!("text expected")
    };
    assert!(!derived.contains(".local"));
    assert_eq!(fields["p26"].effective, Some(FieldValue::one(clean)));
    assert_eq!(fields["p17"].effective, Some(FieldValue::one(derived)));
}

/// The template as the importer builds it when the model sheet has a leftover
/// row 20: every row below moves up by one, the model keeps its addresses.
fn template_without_row_20() -> export_model::ExportTemplate {
    let mut t = template();
    let mut xml = String::from_utf8(t.parts[S_MAIN].clone()).unwrap();
    let sheet = t
        .manifest
        .sheets
        .iter_mut()
        .find(|s| s.name == MAIN)
        .unwrap();
    for c in &mut sheet.cells {
        let (col, row) = xlcalc::addr::parse_a1(&c.addr).unwrap();
        if row > 20 {
            let moved = format!("{}{}", xlcalc::addr::index_to_col(col), row - 1);
            xml = xml.replace(&format!(r#"r="{}""#, c.addr), &format!(r#"r="{moved}""#));
            c.addr = moved;
        }
    }
    // D37 is an empty override cell the manifest does not list.
    xml = xml.replace(r#"r="D37""#, r#"r="D36""#);
    for row in [25, 26, 37, 50, 51] {
        xml = xml.replace(
            &format!(r#"<row r="{row}">"#),
            &format!(r#"<row r="{}">"#, row - 1),
        );
    }
    sheet.deleted_rows = vec![20].try_into().unwrap();
    t.parts.insert(S_MAIN.to_owned(), xml.into_bytes());
    t
}

#[test]
fn export_writes_model_cells_to_the_moved_template_cells() {
    let model =
        CalcModel::from_tables(&common::export::tables_for(&template_without_row_20())).unwrap();
    let parts = read_package(
        &model
            .export(&params(&[
                ("p25", json!("3.5")),
                ("p26", json!("Юг")),
                ("p37", json!("7")),
                (
                    "p50",
                    json!(
                        (0..10)
                            .map(|i| json!(format!("{}.5", i + 20)))
                            .collect::<Vec<_>>()
                    ),
                ),
            ]))
            .unwrap(),
    );
    let main = cells(&parts, S_MAIN);
    let sst = shared_strings(&parts);
    // Model C25, C26, D37, C50:L50 sit one row higher in the file.
    assert_eq!(main["C24"].value(&sst), Val::Num(3.5));
    assert_eq!(main["C25"].value(&sst), Val::Text("Юг".into()));
    assert_eq!(main["D36"].value(&sst), Val::Num(7.0));
    assert_eq!(main["C49"].value(&sst), Val::Num(20.5));
    assert_eq!(main["L49"].value(&sst), Val::Num(29.5));
    // Fresh values of formulas: C37 (file C36) is C25 * 2, C17 stays in place.
    assert_eq!(main["C36"].value(&sst), Val::Num(7.0));
    assert_eq!(main["C17"].value(&sst), Val::Text("Юг!".into()));
    for gone in ["C26", "C37", "D37", "C51"] {
        assert!(!main.contains_key(gone), "{gone} should have moved up");
    }
}

#[test]
fn export_keeps_self_contained_formulas_with_fresh_cached_values() {
    let parts = export(&[("p25", json!("3.5")), ("p26", json!("Юг"))]);
    let main = cells(&parts, S_MAIN);
    let sst = shared_strings(&parts);
    let c17 = &main["C17"];
    assert_eq!(c17.formula.as_deref(), Some(r#"C26&"!""#));
    assert_eq!(c17.t.as_deref(), Some("str"));
    assert_eq!(c17.value(&sst), Val::Text("Юг!".into()));
    assert_eq!(main["C37"].formula.as_deref(), Some("C25*2"));
    assert_eq!(main["C37"].value(&sst), Val::Num(7.0));
    assert_eq!(main["E37"].value(&sst), Val::Num(7.0));
    assert_eq!(main["K11"].value(&sst), Val::Num(0.75));
    assert_eq!(main["C51"].formula.as_deref(), Some("C50*1"));
    assert_eq!(main["H11"].value(&sst), Val::Num(55.0));
    let pass = cells(&parts, S_PASS);
    assert_eq!(pass["B1"].formula.as_deref(), Some("'2. Модель'!C25*2"));
    assert_eq!(pass["B1"].value(&sst), Val::Num(7.0));
}

#[test]
fn export_replaces_derived_formulas_with_typed_values() {
    let parts = export(&[("p25", json!("3.5"))]);
    let sst = shared_strings(&parts);
    let instr = cells(&parts, S_INSTR);
    // Data!A1 = C25 * 3 = 10.5
    assert!(instr["A2"].formula.is_none());
    assert_eq!(instr["A2"].t, None);
    assert_eq!(instr["A2"].v.as_deref(), Some("10.5"));
    assert_eq!(instr["A2"].style.as_deref(), Some("2"));
    assert!(instr["A3"].formula.is_none());
    assert_eq!(instr["A3"].t.as_deref(), Some("inlineStr"));
    assert_eq!(instr["A3"].value(&sst), Val::Text("да".into()));
    assert!(instr["A4"].formula.is_none());
    assert_eq!(instr["A4"].t.as_deref(), Some("b"));
    assert_eq!(instr["A4"].v.as_deref(), Some("1"));
    // An empty-string result is an empty inline string; the cell had no cache.
    assert_eq!(instr["A7"].t.as_deref(), Some("inlineStr"));
    assert_eq!(instr["A7"].value(&sst), Val::Text(String::new()));
    let main = cells(&parts, S_MAIN);
    assert!(main["H5"].formula.is_none());
    assert_eq!(main["H5"].value(&sst), Val::Num(17.5)); // 10.5 + E37 (3.5 * 2)
    // A kept formula that reads the replaced value is evaluated on it.
    assert_eq!(main["I5"].value(&sst), Val::Num(8.75));
}

#[test]
fn export_error_in_derived_cell_is_failed_precondition() {
    let model = CalcModel::from_tables(&tables_with("1/0")).unwrap();
    let err = model.export(&params(&[])).unwrap_err();
    match &err {
        CalcFailure::ModelError { cell, error, .. } => {
            assert!(cell.contains(INSTR) && cell.ends_with("A2"), "{cell}");
            assert_eq!(error, "#DIV/0!");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        tonic::Status::from(err).code(),
        tonic::Code::FailedPrecondition
    );
}

#[test]
fn export_package_passes_forbidden_scan() {
    let bytes = model().export(&params(&[])).unwrap();
    let rules = template().scrub;
    assert_eq!(scan_forbidden(&bytes, &rules), vec![]);
    let parts = read_package(&bytes);
    let workbook = String::from_utf8(parts["xl/workbook.xml"].clone()).unwrap();
    assert!(!workbook.contains(REMOVED));
}

#[test]
fn scan_detects_forbidden_content() {
    let rules = template().scrub;
    let hit = |name: &str, data: &[u8]| !scan_forbidden(&zip_with(name, data), &rules).is_empty();
    assert!(hit("a.xml", b"<t>see http://x.gazprom-neft.ru</t>"));
    assert!(hit("a.xml", b"srv.local"));
    assert!(hit("a.xml", br"\\srv\share\f.xlsx"));
    assert!(hit("a.bin", b"c\0a\0p\0e\0x\0.\0"));
    assert!(hit("a.xml", "лист Данные".as_bytes()));
    assert!(hit(
        "xl/workbook.xml",
        b"<definedNames><definedName name=\"a\">"
    ));
    assert!(hit("a.xml", b"<externalReference r:id=\"1\"/>"));
    assert!(hit("xl/worksheets/s.xml", b"<c><f>[1]Sheet!A1</f></c>"));
    assert!(hit("a.xml", b"NTCuser"));
    // Case does not hide a needle.
    assert!(hit("a.xml", b"<t>ntcUSER GAZPROM-NEFT Capex.</t>"));
    // Sheet names are ordinary words: exact case only.
    assert!(!hit("a.xml", "<t>данные</t>".as_bytes()));
    assert!(hit("a.bin", &utf16("EXTERNALreference")));
    assert!(!hit(
        "xl/worksheets/s.xml",
        b"<c><f>A1+B1[0</f><v>2</v></c>"
    ));
    assert!(!hit("a.xml", b"<t>plain text</t>"));
}

#[test]
fn export_never_evaluates_blanked_cells() {
    // A5 is blanked and its formula is `1/0`: evaluating it would fail.
    let parts = export(&[]);
    let a5 = &cells(&parts, S_INSTR)["A5"];
    assert!(a5.formula.is_none() && a5.v.is_none() && a5.inline.is_none());
    assert_eq!(a5.t, None);
    assert_eq!(a5.style.as_deref(), Some("3"));
}

#[test]
fn export_scrubs_text_values_it_writes() {
    let parts = export(&[("p26", json!("см. http://capex.x.local/p конец"))]);
    let sst = shared_strings(&parts);
    let main = cells(&parts, S_MAIN);
    let Val::Text(user) = main["C26"].value(&sst) else {
        panic!("text expected")
    };
    assert!(
        !user.contains(".local") && !user.contains("capex"),
        "{user}"
    );
    // A text result of a kept formula is cleaned too.
    let Val::Text(c17) = main["C17"].value(&sst) else {
        panic!("text expected")
    };
    assert!(!c17.contains(".local"), "{c17}");
    // A text result of a derived formula.
    let Val::Text(a6) = cells(&parts, S_INSTR)["A6"].value(&sst) else {
        panic!("text expected")
    };
    assert!(a6.starts_with("go") && !a6.contains(".local"), "{a6}");
    for (name, bytes) in &parts {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains(".local"), "{name}");
    }
}

#[test]
fn export_is_deterministic_for_same_inputs() {
    let shared = model();
    let args = params(&[("p25", json!("3.5")), ("p26", json!("Юг"))]);
    let first = shared.export(&args).unwrap();
    assert_eq!(first, shared.export(&args).unwrap());
    let fresh = model().export(&args).unwrap();
    assert_eq!(first, fresh, "a fresh model gives the same bytes");
    assert_ne!(first, shared.export(&params(&[])).unwrap());
}

#[test]
fn export_formulas_use_only_kept_sheets() {
    let parts = export(&[("p25", json!("3.5"))]);
    let kept = [INSTR, PASS, MAIN];
    let mut formulas = 0;
    for path in [S_INSTR, S_PASS, S_MAIN] {
        for (addr, cell) in cells(&parts, path) {
            if let Some(f) = cell.formula {
                formulas += 1;
                assert!(!f.contains('['), "{addr}: {f}");
                for sheet in xlcalc::referenced_sheets(&f).unwrap() {
                    assert!(kept.contains(&sheet.as_str()), "{addr}: {f}");
                }
            }
        }
    }
    assert!(formulas >= 18, "{formulas}");
    // Exactly the three sheets, none hidden, no names.
    let workbook = String::from_utf8(parts["xl/workbook.xml"].clone()).unwrap();
    assert_eq!(workbook.matches("<sheet ").count(), 3);
    assert!(!workbook.contains("state=") && !workbook.contains("definedName"));
}

#[test]
fn export_unknown_field_is_invalid_param() {
    let err = model()
        .export(&params(&[("nope", json!("1"))]))
        .unwrap_err();
    assert!(matches!(err, CalcFailure::InvalidParam { ref field, .. } if field == "nope"));
    let err = model().export(&params(&[("p17", json!("1"))])).unwrap_err();
    assert!(matches!(err, CalcFailure::InvalidParam { .. }));
}

#[test]
fn export_without_template_fails_with_no_template() {
    let mut t = tables();
    t.remove("__export_template");
    t.remove("__export_cells");
    let err = CalcModel::from_tables(&t)
        .unwrap()
        .export(&params(&[]))
        .unwrap_err();
    assert_eq!(err, CalcFailure::NoExportTemplate);
}

const CELL_LIMIT: usize = 32_767;

fn invalid_field(err: &CalcFailure) -> &str {
    match err {
        CalcFailure::InvalidParam { field, why } => {
            assert_ne!(why, "");
            field
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn export_rejects_user_text_with_forbidden_words_as_invalid_argument() {
    let sentence = format!("см. {REMOVED} подробнее");
    assert!(model().export(&params(&[("p26", json!("данные"))])).is_ok());
    for bad in [
        "capex.test",
        "CAPEX.test",
        "Gazprom-Neft",
        "gazprom-neft.local",
        "NTCuser",
        "externalReference",
        sentence.as_str(),
    ] {
        let err = model().export(&params(&[("p26", json!(bad))])).unwrap_err();
        assert_eq!(invalid_field(&err), "p26", "{bad}");
        let msg = tonic::Status::from(err.clone());
        assert_eq!(msg.code(), tonic::Code::InvalidArgument, "{bad}");
        assert!(msg.message().contains("p26"), "{bad}");
        assert!(
            !msg.message().to_lowercase().contains(&bad.to_lowercase()),
            "{bad}"
        );
    }
    // Harmless text still goes through.
    export(&[("p26", json!("Юг"))]);
}

#[test]
fn export_scrubs_internal_urls_in_user_text_instead_of_failing() {
    let parts = export(&[("p26", json!("см. http://x.gazprom-neft.local/a конец"))]);
    let sst = shared_strings(&parts);
    let Val::Text(user) = cells(&parts, S_MAIN)["C26"].value(&sst) else {
        panic!("text expected")
    };
    assert!(user.starts_with("см.") && user.ends_with("конец"), "{user}");
    assert!(
        !user.contains("gazprom") && !user.contains(".local"),
        "{user}"
    );
}

#[test]
fn export_rejects_text_longer_than_a_cell() {
    let long = "я".repeat(CELL_LIMIT + 1);
    let err = model()
        .export(&params(&[("p26", json!(long))]))
        .unwrap_err();
    assert_eq!(invalid_field(&err), "p26");
    assert_eq!(
        tonic::Status::from(err).code(),
        tonic::Code::InvalidArgument
    );
}

#[test]
fn export_rejects_formula_text_longer_than_a_cell() {
    // C17 = C26 & "!" : the user text fits, the formula result does not.
    let at_edge = export(&[("p26", json!("a".repeat(CELL_LIMIT - 1)))]);
    assert!(
        matches!(val(&at_edge, S_MAIN, "C17"), Val::Text(t) if t.chars().count() == CELL_LIMIT)
    );
    let err = model()
        .export(&params(&[("p26", json!("a".repeat(CELL_LIMIT)))]))
        .unwrap_err();
    assert!(
        matches!(err, CalcFailure::ModelError { ref cell, .. } if cell.ends_with("C17")),
        "{err:?}"
    );
    assert_eq!(
        tonic::Status::from(err).code(),
        tonic::Code::FailedPrecondition
    );
}

#[test]
fn export_fails_when_a_kept_formula_names_a_removed_sheet() {
    let m = model_with_patched_part(
        S_PASS,
        "<f>'2. Модель'!C25*2</f>",
        &format!("<f>{REMOVED}!A1</f>"),
    );
    let err = m.export(&params(&[])).unwrap_err();
    let CalcFailure::Internal(msg) = &err else {
        panic!("{err:?}")
    };
    assert!(msg.contains(REMOVED), "details are kept for the log: {msg}");
    let status = tonic::Status::from(err);
    assert_eq!(status.code(), tonic::Code::Internal);
    assert_eq!(status.message(), "internal error");
}

#[test]
fn export_fails_loudly_on_a_shared_formula_in_the_template() {
    let child = model_with_patched_part(
        S_PASS,
        "<f>'2. Модель'!C25*2</f>",
        r#"<f t="shared" si="0"/>"#,
    );
    assert!(matches!(
        child.export(&params(&[])).unwrap_err(),
        CalcFailure::Internal(_)
    ));
    let master = model_with_patched_part(
        S_PASS,
        "<f>'2. Модель'!C25*2</f>",
        r#"<f t="shared" ref="B1:B2" si="0">'2. Модель'!C25*2</f>"#,
    );
    assert!(matches!(
        master.export(&params(&[])).unwrap_err(),
        CalcFailure::Internal(_)
    ));
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn scan_finds_xml_escaped_sheet_names() {
    let rules =
        export_model::ScrubRules::new(vec!["Вспом.листы -->".to_owned(), "A&B 'q'".to_owned()]);
    let hit = |data: &str| !scan_forbidden(&zip_with("a.xml", data.as_bytes()), &rules).is_empty();
    assert!(hit("<t>Вспом.листы --&gt;</t>"));
    assert!(hit("<t>Вспом.листы --></t>"));
    assert!(hit("<t>A&amp;B &apos;q&apos;</t>"));
    assert!(hit("<t>A&amp;B &#39;q&#39;</t>") || hit("<t>A&amp;B 'q'</t>"));
    assert!(!hit("<t>Вспом.листы</t>"));
}

#[test]
fn scan_treats_an_unparsable_worksheet_as_a_finding() {
    let rules = template().scrub;
    let bad = zip_with(
        "xl/worksheets/s.xml",
        b"<worksheet><c><f>A1</c></worksheet>",
    );
    assert_ne!(scan_forbidden(&bad, &rules), vec![]);
    let good = zip_with(
        "xl/worksheets/s.xml",
        b"<worksheet><c><f>A1</f></c></worksheet>",
    );
    assert_eq!(scan_forbidden(&good, &rules), vec![]);
}

fn png(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in chunks {
        out.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
        out.extend(*kind);
        out.extend(data);
        out.extend([0; 4]); // the scan does not check CRCs
    }
    out
}

#[test]
fn scan_reads_png_text_chunks_but_skips_pixels() {
    use std::io::Write;
    let rules = template().scrub;
    let hit = |data: &[u8]| !scan_forbidden(&zip_with("xl/media/i.png", data), &rules).is_empty();
    // `\\444\` in compressed pixels is chance, not a path.
    assert!(!hit(&png(&[(b"IDAT", br"ab\\444\cd".to_vec())])));
    assert!(hit(&png(&[(
        b"tEXt",
        b"Comment\0\\\\srv\\share\\f".to_vec()
    )])));
    assert!(hit(&png(&[(
        b"iTXt",
        b"Comment\0\0\0\0\0\\\\srv\\share\\f".to_vec()
    )])));
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(br"\\srv\share\f").unwrap();
    let mut payload = b"Comment\0\0".to_vec();
    payload.extend(z.finish().unwrap());
    assert!(hit(&png(&[(b"zTXt", payload)])));
}
