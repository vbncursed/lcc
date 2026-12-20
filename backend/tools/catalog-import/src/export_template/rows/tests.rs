#![allow(clippy::unwrap_used)]

use super::{Fate, RowCut};

const CUT: RowCut<'_> = RowCut {
    sheet: "S",
    rows: &[3, 7],
};

/// The rule text and whether it was kept.
fn text_of_fate(fate: Fate) -> (bool, String) {
    let is_kept = matches!(fate, Fate::Kept(_));
    let (Fate::Kept(text) | Fate::Dropped(text)) = fate;
    (is_kept, text)
}

fn expect_fate(fate: Fate, want_kept: bool) -> String {
    let (is_kept, text) = text_of_fate(fate);
    assert_eq!(is_kept, want_kept, "kept: {is_kept}, text: {text}");
    text
}

fn kept(fate: Fate) -> String {
    expect_fate(fate, true)
}

fn dropped(fate: Fate) -> String {
    expect_fate(fate, false)
}

#[test]
fn ignored_errors_keep_only_entries_that_survive_the_cut() {
    let raw = concat!(
        r#"<ignoredErrors><ignoredError sqref="A3" numberStoredAsText="1"/>"#,
        r#"<ignoredError sqref="B8" formula="1"/></ignoredErrors>"#,
    );
    let out = CUT.ignored_errors("S", raw).unwrap();
    assert!(
        !out.contains("A3") && out.contains(r#"sqref="B6""#),
        "{out}"
    );
    assert_eq!(CUT.ignored_errors("T", raw).unwrap(), raw);
    let all_cut = r#"<ignoredErrors><ignoredError sqref="A3"/></ignoredErrors>"#;
    assert_eq!(CUT.ignored_errors("S", all_cut).unwrap(), "");
}

#[test]
fn ranges_shrink_and_vanish() {
    let r = |p: &str| CUT.range("S", p);
    assert_eq!(r("A2"), Some("A2".into()));
    assert_eq!(r("A3"), None);
    assert_eq!(r("A4"), Some("A3".into()));
    assert_eq!(r("A8"), Some("A6".into()));
    assert_eq!(r("B2:C9"), Some("B2:C7".into()));
    assert_eq!(r("B3:C3"), None);
    assert_eq!(r("B3:C4"), Some("B3:C3".into()));
    assert_eq!(CUT.range("T", "A8"), Some("A8".into()));
    assert_eq!(CUT.sqref("S", "A3 B4 C5:C8"), Some("B3 C4:C6".into()));
}

#[test]
fn drawing_anchor_rows_are_zero_based() {
    let xml = "<xdr:row>1</xdr:row><xdr:row>2</xdr:row><xdr:row>8</xdr:row>";
    assert_eq!(
        CUT.drawing("S", xml),
        "<xdr:row>1</xdr:row><xdr:row>2</xdr:row><xdr:row>6</xdr:row>"
    );
    assert_eq!(CUT.drawing("T", xml), xml);
    // another prefix is shifted too; a closing tag or text is not
    assert_eq!(
        CUT.drawing("S", "<cdr:row>8</cdr:row>"),
        "<cdr:row>6</cdr:row>"
    );
    assert_eq!(CUT.drawing("S", "</x:row>8:row>9"), "</x:row>8:row>9");
}

#[test]
fn rule_with_its_first_rows_cut_keeps_the_rest_rebased_to_the_new_anchor() {
    let raw = concat!(
        r#"<conditionalFormatting sqref="B3:B9"><cfRule type="expression" priority="1">"#,
        r#"<formula>LEFT($C3,1)="x"</formula></cfRule></conditionalFormatting>"#,
    );
    // Row 3 is cut, so the range starts at old row 4 (new row 3); the
    // formula, written for B3, now reads the row of its new top-left cell.
    let out = kept(CUT.conditional("S", raw).unwrap());
    assert!(out.contains(r#"sqref="B3:B7""#), "{out}");
    assert!(out.contains(r#"LEFT($C3,1)="x""#), "{out}");
    // Anchor row 5 survives: no rebase, row 7 is cut inside the range.
    let raw = raw.replace("B3:B9", "B5:B9").replace("$C3", "$C5");
    let out = kept(CUT.conditional("S", &raw).unwrap());
    assert!(
        out.contains(r#"sqref="B4:B7""#) && out.contains("$C4"),
        "{out}"
    );
}

#[test]
fn rule_wholly_inside_cut_rows_is_dropped_with_a_reason() {
    let raw = concat!(
        r#"<conditionalFormatting sqref="B7"><cfRule type="expression" priority="1"><formula>"#,
        r#"$A7&gt;0</formula></cfRule></conditionalFormatting>"#,
    );
    let why = dropped(CUT.conditional("S", raw).unwrap());
    assert!(why.contains("B7") && why.contains("Удалить"), "{why}");
}

#[test]
fn rule_reading_a_cut_row_with_an_absolute_reference_is_dropped() {
    let raw = concat!(
        r#"<conditionalFormatting sqref="B4:B6"><cfRule type="expression" priority="1">"#,
        r#"<formula>$A$3&gt;0</formula></cfRule></conditionalFormatting>"#,
    );
    assert!(matches!(
        CUT.conditional("S", raw).unwrap(),
        Fate::Dropped(_)
    ));
}

#[test]
fn several_unknown_functions_lower_case_and_literals_with_stand_in_names() {
    let f = |t: &str| CUT.formula("S", t).unwrap();
    assert_eq!(f("LEFT($C8,1)&MID($C8,1,2)"), "LEFT($C6,1)&MID($C6,1,2)");
    assert_eq!(f("left($C8,1)=\"x\""), "left($C6,1)=\"x\"");
    // A stand-in name inside a string literal does not confuse the swap.
    assert_eq!(f("LEFT($C8,1)=\"SUM(\""), "LEFT($C6,1)=\"SUM(\"");
    assert_eq!(f("LEFT(MAX($C8,1),1)"), "LEFT(MAX($C6,1),1)");
}

#[test]
fn formulas_with_unknown_functions_are_moved_too() {
    assert_eq!(
        CUT.formula("S", r#"LEFT($C$8,1)="2""#).as_deref(),
        Ok(r#"LEFT($C$6,1)="2""#)
    );
}
