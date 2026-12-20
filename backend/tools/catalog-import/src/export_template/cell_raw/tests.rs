#![allow(clippy::unwrap_used)] // why: test setup; a panic is the failure report

use export_model::{ScrubRules, ValueType};

use super::{Raw, frozen};

fn raw(t: Option<&str>, v: Option<&str>, is: Option<&str>) -> Raw {
    Raw {
        r: "A1".to_owned(),
        at: "A1".to_owned(),
        s: None,
        t: t.map(str::to_owned),
        v: v.map(str::to_owned),
        f: None,
        is: is.map(str::to_owned),
    }
}

fn freeze(c: &Raw, ty: ValueType) -> Option<String> {
    frozen(c, ty, &ScrubRules::new(vec!["Hidden".to_owned()]))
}

#[test]
fn a_frozen_value_is_written_in_the_cell_type_of_the_column() {
    let num = freeze(&raw(None, Some("5"), None), ValueType::Number).unwrap();
    assert_eq!(num, r#"<c r="A1"><v>5</v></c>"#);
    let flag = freeze(&raw(Some("b"), Some("1"), None), ValueType::Bool).unwrap();
    assert_eq!(flag, r#"<c r="A1" t="b"><v>1</v></c>"#);
    let err = freeze(&raw(Some("e"), Some("#N/A"), None), ValueType::Text).unwrap();
    assert_eq!(err, r#"<c r="A1" t="e"><v>#N/A</v></c>"#);
}

#[test]
fn frozen_text_is_inline_and_keeps_edge_spaces() {
    let plain = freeze(&raw(Some("str"), Some("ab"), None), ValueType::Text).unwrap();
    assert_eq!(plain, r#"<c r="A1" t="inlineStr"><is><t>ab</t></is></c>"#);
    let padded = freeze(&raw(Some("str"), Some(" ab"), None), ValueType::Text).unwrap();
    assert!(
        padded.contains(r#"<t xml:space="preserve"> ab</t>"#),
        "{padded}"
    );
}

#[test]
fn an_inline_string_wins_and_missing_or_blanked_values_give_none() {
    let inline = raw(Some("inlineStr"), None, Some("<is><t>hi</t></is>"));
    let out = freeze(&inline, ValueType::Text).unwrap();
    assert!(
        out.contains(r#"t="inlineStr""#) && out.contains("hi"),
        "{out}"
    );
    assert_eq!(freeze(&raw(None, None, None), ValueType::Number), None);
    assert_eq!(
        freeze(&raw(Some("str"), Some("Hidden"), None), ValueType::Text),
        None
    );
}
