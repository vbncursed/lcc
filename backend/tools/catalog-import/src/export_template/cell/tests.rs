#![allow(clippy::unwrap_used)]

use super::*;
use crate::export_template::strings::SharedStrings;

const NO_CUT: RowCut<'static> = RowCut {
    sheet: "",
    rows: &[],
};

/// Rewrites `cell` on sheet `A` with `cut` and returns the XML and the manifest cells.
fn rewrite(
    cell: &str,
    removed: &[&str],
    cut: RowCut<'_>,
) -> Result<(String, Vec<ManifestCell>), ExportTemplateError> {
    let names = HashMap::new();
    let scrub = ScrubRules::new(removed.iter().map(|s| (*s).to_owned()).collect());
    let kept = ["A", "B", "C"];
    let env = Env {
        sheet: "A",
        kept: &kept,
        names: &names,
        scrub: &scrub,
        clear: &[],
        cut,
    };
    let sst = SharedStrings::default();
    let mut strings = StringsBuilder::new(&sst);
    let mut rewriter = CellRewriter::new(&env);
    let xml = rewriter.rewrite(cell, &mut strings)?;
    Ok((xml, rewriter.cells))
}

fn run(cell: &str, removed: &[&str]) -> Result<String, ExportTemplateError> {
    rewrite(cell, removed, NO_CUT).map(|(xml, _)| xml)
}

#[test]
fn live_formula_with_a_removed_sheet_name_in_a_literal_is_an_error() {
    let bad = r#"<c r="A1" t="str"><f>"see Hidden sheet"&amp;B1</f><v>x</v></c>"#;
    let err = run(bad, &["Hidden sheet"]).unwrap_err();
    assert!(
        matches!(
            err, ExportTemplateError::FormulaMentionsRemovedSheet { ref name, .. }
                if name == "Hidden sheet"
        ),
        "{err}"
    );
    // Without the name the same shape is fine, and a frozen (class B)
    // formula is not checked: it is replaced by its value.
    assert!(
        run(
            r#"<c r="A1" t="str"><f>"ok"&amp;B1</f><v>x</v></c>"#,
            &["Hidden sheet"]
        )
        .is_ok()
    );
    assert!(run(r#"<c r="A1"><f>Hidden!A1</f><v>1</v></c>"#, &["Hidden"]).is_ok());
}

#[test]
fn an_empty_styled_cell_keeps_its_text_and_moves_only_its_address() {
    let empty = r#"<c r="B5" s="3"/>"#;
    assert_eq!(run(empty, &[]).unwrap(), empty);
    // Row 2 of sheet A is cut: source row 5 sits at row 4 of the template.
    let cut = RowCut {
        sheet: "A",
        rows: &[2],
    };
    let (xml, cells) = rewrite(empty, &[], cut).unwrap();
    assert_eq!(xml, r#"<c r="B4" s="3"/>"#);
    assert_eq!(cells, vec![]);
}

#[test]
fn a_frozen_formula_whose_value_is_hidden_is_blanked_whichever_way_the_value_is_stored() {
    let blanked = |cell: &str| {
        let (_, cells) = rewrite(cell, &["Hidden"], NO_CUT).unwrap();
        cells[0].blanked
    };
    // A value that names a removed sheet cannot be written.
    assert!(blanked(
        r#"<c r="A1" t="inlineStr"><f>Hidden!A1</f><is><t>Hidden</t></is></c>"#
    ));
    assert!(blanked(
        r#"<c r="A1" t="str"><f>Hidden!A1</f><v>Hidden</v></c>"#
    ));
    // A formula that never had a value stays as it is.
    assert!(!blanked(r#"<c r="A1"><f>Hidden!A1</f></c>"#));
}
