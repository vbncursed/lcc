#![allow(clippy::unwrap_used)]

use xlcalc::translate;

fn t(f: &str, dc: i64, dr: i64) -> String {
    translate(f, dc, dr).unwrap()
}

#[test]
fn translate_shifts_relative_refs_only() {
    assert_eq!(t("$A$1+B2", 1, 2), "$A$1+C4");
    assert_eq!(t("$A1+B$2", 1, 2), "$A3+C$2");
}

#[test]
fn translate_keeps_sheet_part_and_absolute_parts() {
    assert_eq!(
        t("'2. Модель'!$C$22+Нормативы!B2", 3, 4),
        "'2. Модель'!$C$22+Нормативы!E6"
    );
    assert_eq!(t("SUM('A b'!C$3:$D5)", 1, 1), "SUM('A b'!D$3:$D6)");
}

#[test]
fn translate_shifts_columns_of_whole_column_ref() {
    assert_eq!(t("F:F", 1, 5), "G:G");
    assert_eq!(t("$F:F", 1, 5), "$F:G");
    assert_eq!(
        t("'3.1 Расчет САРЕХ ПАТ'!F:F", 2, 0),
        "'3.1 Расчет САРЕХ ПАТ'!H:H"
    );
}

#[test]
fn translate_shifts_rows_of_whole_row_ref() {
    assert_eq!(t("1:1", 7, 2), "3:3");
    assert_eq!(t("$1:3", 7, 2), "$1:5");
}

#[test]
fn translate_below_row_one_gives_ref_error() {
    assert_eq!(t("A1", 0, -1), "#REF!");
    assert_eq!(t("A1+B5", -1, 0), "#REF!+A5");
    assert_eq!(t("$A$1", -5, -5), "$A$1");
    assert_eq!(t("XFD1", 1, 0), "#REF!");
    assert_eq!(t("A1048576", 0, 1), "#REF!");
    assert_eq!(t("A:A", -1, 0), "#REF!");
}

#[test]
fn translate_range_shifts_both_ends() {
    assert_eq!(t("A1:B2", 1, 1), "B2:C3");
    assert_eq!(t("$A1:B$2", 1, 1), "$A2:C$2");
    // One end falling off the sheet invalidates the whole range.
    assert_eq!(t("A1:B2", 0, -1), "#REF!");
}

#[test]
fn translate_propagates_parse_errors() {
    assert!(translate("SUM(", 1, 1).is_err());
    assert!(translate("INDIRECT(A1)", 1, 1).is_err());
}

#[test]
fn delete_row_shifts_shrinks_and_breaks() {
    let d = |f: &str| xlcalc::delete_row(f, "S", "S", 5).unwrap();
    assert_eq!(d("A4+A5+A6+$B$9"), "A4+#REF!+A5+$B$8");
    assert_eq!(
        d("SUM(A3:A9)+SUM(A5:A6)+SUM(A5:A5)+SUM(A1:A4)"),
        "SUM(A3:A8)+SUM(A5:A5)+SUM(#REF!)+SUM(A1:A4)"
    );
    assert_eq!(d("SUM(7:9)+SUM(C:D)"), "SUM(6:8)+SUM(C:D)");
    // Other sheets are left alone; qualified refs to the target move.
    assert_eq!(d("T!A9+S!A9"), "T!A9+S!A8");
    assert_eq!(
        xlcalc::delete_row("A9+T!A9", "S", "T", 5).unwrap(),
        "A9+T!A8"
    );
}
