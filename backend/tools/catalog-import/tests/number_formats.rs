#![allow(clippy::unwrap_used)] // why: test code

mod support;

use std::fmt::Write;

use catalog_import::{form_schema, report::Report, xlsx};
use serde_json::Value;
use support::{Book, num, row, sheet_xml, txt};

fn style_xml() -> String {
    let formats = r#"<numFmts><numFmt numFmtId="164" formatCode="0.00%"/><numFmt numFmtId="165" formatCode="0.00\%"/><numFmt numFmtId="166" formatCode="0.00&amp;quot;%&amp;quot;"/></numFmts>"#
        .replace("&amp;quot;", "&quot;");
    let mut xfs = String::new();
    for (i, fmt) in [0, 0, 9, 10, 164, 165, 166, 0, 0].iter().enumerate() {
        let fill = if i == 0 {
            0
        } else if i == 8 {
            3
        } else {
            2
        };
        write!(xfs, r#"<xf numFmtId="{fmt}" fillId="{fill}"/>"#).unwrap();
    }
    format!(
        r#"<styleSheet>{formats}<fills><fill/><fill/><fill><patternFill patternType="solid"><fgColor rgb="FFCCFFCC"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFFFFCC"/></patternFill></fill></fills><cellXfs>{xfs}</cellXfs></styleSheet>"#
    )
}

fn scalar(n: u32, style: u32) -> String {
    row(
        n,
        &[
            num(&format!("A{n}"), 0, "1"),
            txt(&format!("B{n}"), 0, "Число"),
            num(&format!("C{n}"), style, "0.035"),
        ],
    )
}

fn series(n: u32, styles: &[u32]) -> String {
    let cols = ["C", "D", "E", "F", "G", "H", "I", "J", "K", "L"];
    let mut header = vec![
        num(&format!("A{n}"), 0, "1"),
        txt(&format!("B{n}"), 0, "Ряд"),
    ];
    header.extend(
        cols.iter()
            .enumerate()
            .map(|(i, c)| txt(&format!("{c}{n}"), 0, &format!("{} год", i + 1))),
    );
    let shares = cols
        .iter()
        .zip(styles)
        .map(|(c, s)| num(&format!("{c}{}", n + 1), *s, "0.035"))
        .collect::<Vec<_>>();
    row(n, &header) + &row(n + 1, &shares)
}

fn field<'a>(schema: &'a Value, id: &str) -> &'a Value {
    schema["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
        .unwrap()
}

#[test]
fn extracts_percent_styles_without_scaling_and_rejects_mixed_series() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = row(6, &[txt("P6", 1, "ввод")]) + &row(8, &[txt("P8", 8, "справочник")]);
    rows += &row(15, &[txt("A15", 0, "1. ГРУППА")]);
    for n in 16..29 {
        rows += &scalar(n, if n % 2 == 0 { 2 } else { 3 });
    }
    rows += &scalar(29, 4);
    rows += &scalar(30, 5);
    rows += &scalar(31, 6);
    rows += &scalar(32, 7);
    rows += &series(33, &[2; 10]);
    rows += &series(35, &[3; 10]);
    rows += &series(37, &[2, 2, 2, 2, 2, 2, 2, 2, 2, 7]);
    let path = Book::new()
        .sheet("2. Модель", sheet_xml(&rows, ""))
        .styles(style_xml())
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    let schema = form_schema::extract(&wb, &mut Report::default()).unwrap();
    for n in 16..30 {
        let f = field(&schema, &format!("p{n}"));
        assert_eq!(f["number_format"], "percent");
        assert_eq!(f["initial"], "0.035");
    }
    for n in 30..33 {
        assert_eq!(field(&schema, &format!("p{n}"))["number_format"], "number");
    }
    for n in [33, 35] {
        assert_eq!(field(&schema, &format!("p{n}"))["number_format"], "percent");
    }
    assert_eq!(field(&schema, "p37")["number_format"], "unknown");
}
