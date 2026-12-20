use export_model::{DeletedRows, ScrubRules, source_row, template_row};

#[test]
fn capex_attribution_is_removed_and_useful_text_is_kept() {
    let rules = ScrubRules::default();
    assert_eq!(
        rules.text("Описание (по данным ИТ САРЕХ http://server.local/a): 12 руб."),
        "Описание: 12 руб."
    );
    assert_eq!(rules.text("Данные по данным ИТ САРЕХ"), "Данные");
    assert_eq!(rules.text("Удельная стоимость за км для Томской обл. (по данным ИТ САРЕХ http://srv.local/a): 12 руб."), "12 руб.");
}

#[test]
fn sheet_mentions_are_whole_words() {
    let rules = ScrubRules::new(vec![
        " Q ".to_owned(),
        "Нормативы".to_owned(),
        "  ".to_owned(),
    ]);
    assert_eq!(rules.removed_sheets, ["Q", "Нормативы"]);
    assert!(rules.names_sheet(" Q "));
    assert!(!rules.mentions_sheet("Quick brown"));
    assert!(!rules.mentions_sheet("Z1Q2"));
    assert!(rules.mentions_sheet("'Q'!A1+1"));
    assert!(rules.mentions_sheet("см. Нормативы."));
    assert!(!rules.mentions_sheet("Нормативы2020"));
    assert_eq!(rules.mentioned_sheet("=Нормативы!B2"), Some("Нормативы"));
    assert_eq!(rules.mentioned_sheet("=Qx!B2"), None);
}

#[test]
fn deleted_rows_must_be_strictly_ascending() {
    assert!(DeletedRows::new(vec![]).is_ok());
    assert!(DeletedRows::new(vec![1, 4, 9]).is_ok());
    for bad in [vec![1, 1, 1], vec![4, 2], vec![0, 3]] {
        assert!(DeletedRows::new(bad.clone()).is_err(), "{bad:?}");
        assert!(serde_json::from_value::<DeletedRows>(serde_json::json!(bad)).is_err());
    }
}

#[test]
fn row_maps_never_underflow_on_bad_slices() {
    // not reachable through DeletedRows; the free functions stay total anyway
    assert_eq!(template_row(&[1, 1, 1], 2), Some(0));
    assert_eq!(template_row(&[], 5), Some(5));
    assert_eq!(source_row(&[], 5), 5);
}

#[test]
fn workbook_paths_are_cut_out_of_text() {
    let rules = ScrubRules::default();
    let t = |s: &str| rules.scrub_text(s).into_owned();
    assert_eq!(t("см. /dir/book.xlsx далее"), "см.  далее");
    assert_eq!(t("C:\\dir\\book.XLSM end"), " end");
    assert_eq!(t("book.xlsx"), "book.xlsx", "no directory, not a path");
    assert_eq!(t("/a/b.xlsxx"), "/a/b.xlsxx", "longer extension");
    // the second path overlaps the first one's backward scan, so it stays
    assert_eq!(t("/a/one.xlsx and /b/two.xls"), " and /b/two.xls");
    assert_eq!(t("\"/a/b.xlsx\""), "\"\"", "a quote ends the path");
    assert_eq!(t("a/b.xlsx(1)"), "(1)");
}

#[test]
fn range_ends_move_by_the_deleted_rows_above_and_at_them() {
    use export_model::{shift_end, shift_start};
    let gone = [3, 7];
    // Start of a range: a deleted row hands the start to the next kept row.
    assert_eq!(
        [2, 3, 4, 7, 8].map(|r| shift_start(&gone, r)),
        [2, 3, 3, 6, 6]
    );
    // End of a range: a deleted row hands the end to the kept row above.
    assert_eq!(
        [2, 3, 4, 7, 8].map(|r| shift_end(&gone, r)),
        [2, 2, 3, 5, 6]
    );
    assert_eq!(shift_start(&[], 9), 9);
}

#[test]
fn names_sheet_matches_only_a_removed_name() {
    let rules = ScrubRules::new(vec!["Q".to_owned()]);
    assert!(rules.names_sheet("Q"));
    assert!(rules.names_sheet("  Q "));
    assert!(!rules.names_sheet("Z"));
    assert!(!rules.names_sheet("QQ"));
}

#[test]
fn internal_urls_are_cut_and_the_rest_is_kept() {
    let rules = ScrubRules::default();
    let t = |s: &str| rules.text(s);
    assert_eq!(t("go http://srv.local/x now"), "go  now");
    assert_eq!(t("http://srv.local/x"), "");
    assert_eq!(t("HTTPS://SRV.LOCAL:8080/a?b#c end"), " end");
    assert_eq!(t("(see http://srv.local/x) ok"), "(see ) ok");
    assert_eq!(t("a http://one.local/x b http://two.local/y c"), "a  b  c");
    // external hosts, `.local` outside the host, and a bare `://` stay
    assert_eq!(
        t("see https://example.com/a b"),
        "see https://example.com/a b"
    );
    assert_eq!(
        t("http://example.com/x.local"),
        "http://example.com/x.local"
    );
    assert_eq!(t("://srv.local/x"), "://srv.local/x");
    assert_eq!(t("1 ://srv.local/x"), "1 ://srv.local/x");
}

#[test]
fn unc_paths_are_cut_to_the_end_of_the_line() {
    let rules = ScrubRules::default();
    let t = |s: &str| rules.text(s);
    assert_eq!(t("see \\\\host\\share\\f.txt\nnext"), "see \nnext");
    assert_eq!(t("x \\\\host\\a\r\nnext"), "x \r\nnext");
    assert_eq!(t("a \\\\ b"), "a \\\\ b", "no host after the slashes");
    assert_eq!(t("tail\\\\"), "tail\\\\");
    assert_eq!(t("1 \\\\ 2 \\\\h\\s"), "1 \\\\ 2 ");
}

#[test]
fn text_and_blanks_report_what_cleaning_did() {
    let rules = ScrubRules::new(vec!["Q".to_owned()]);
    assert_eq!(rules.text("hello"), "hello");
    assert_eq!(rules.text("see /a/b.xlsx now"), "see  now");
    assert_eq!(rules.text("Q"), "");
    assert!(rules.blanks("/a/b.xlsx"));
    assert!(rules.blanks("Q"));
    assert!(!rules.blanks("hello"), "nothing removed");
    assert!(!rules.blanks("   "), "blank but nothing removed");
    assert!(!rules.blanks("see /a/b.xlsx"), "something visible is left");
}

#[test]
fn template_scrub_text_runs_the_rules() {
    let t = export_model::ExportTemplate {
        parts: std::collections::BTreeMap::new(),
        manifest: export_model::Manifest::default(),
        scrub: ScrubRules::new(vec!["Q".to_owned()]),
    };
    assert_eq!(t.scrub_text("Q"), "");
    assert_eq!(t.scrub_text("a /d/b.xlsx"), "a ");
    assert_eq!(t.scrub_text("plain"), "plain");
}

#[test]
fn deleted_rows_compare_and_convert_as_lists() {
    let d = DeletedRows::new(vec![2, 5]).expect("ascending");
    assert_eq!(d, [2, 5]);
    assert_ne!(d, [2, 6]);
    assert_ne!(d, [2]);
    assert_eq!(Vec::<u32>::from(d), vec![2, 5]);
}

#[test]
fn manifest_sheet_omits_empty_deleted_rows_when_serialized() {
    let sheet = |rows: Vec<u32>| export_model::ManifestSheet {
        name: "S".to_owned(),
        part_path: "p".to_owned(),
        cells: vec![],
        deleted_rows: DeletedRows::new(rows).expect("ascending"),
    };
    let none = serde_json::to_value(sheet(vec![])).expect("serializes");
    assert!(none.get("deleted_rows").is_none());
    let some = serde_json::to_value(sheet(vec![4, 9])).expect("serializes");
    assert_eq!(some["deleted_rows"], serde_json::json!([4, 9]));
}
