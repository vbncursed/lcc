use super::{general, split_a1};

#[test]
fn numbers_are_written_like_excel_general() {
    assert_eq!(general("1.5999999999999999"), "1.6");
    assert_eq!(general("2"), "2");
    assert_eq!(general("0.1"), "0.1");
    assert_eq!(general("-3.25"), "-3.25");
    assert_eq!(general("n/a"), "n/a");
}

#[test]
fn split_a1_accepts_addresses_and_rejects_the_rest() {
    assert_eq!(split_a1("C16"), Some(("C", 3, 16)));
    assert_eq!(split_a1("$C$16"), Some(("$C$", 3, 16)));
    assert_eq!(split_a1("XFD1048576"), Some(("XFD", 16_384, 1_048_576)));
    for bad in [
        "",
        "16",
        "C",
        "AAAAAAAA1",
        "A-1",
        "A.1",
        "A 1",
        "XFE1",
        "A0",
        "A1048577",
    ] {
        assert_eq!(split_a1(bad), None, "{bad}");
    }
}
