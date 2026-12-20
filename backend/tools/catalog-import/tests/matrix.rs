#![allow(clippy::excessive_nesting, clippy::too_many_lines)] // why: test code
#![allow(
    clippy::unwrap_used,
    clippy::format_collect,
    clippy::format_push_string
)]

mod support;

use std::path::Path;

use catalog::store::Store;
use catalog_import::error::ImportError;
use catalog_import::matrix::{self, MatrixError};
use catalog_import::xlsx::XlsxError;
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use support::{Book, NS, sheet_xml};

const NAMES: [&str; 6] = [
    "1 Матрица сред по ГОСТ",
    "2 Матрица по регионам",
    "3 Системные требования",
    "4 Общие характеристики",
    "5 Объекты проектирования",
    "6 Особые требования Компании",
];
const MEDIA: &str = NAMES[0];
const REGIONS: &str = NAMES[1];
const REQUIREMENTS: &str = NAMES[2];

// xf index -> fill: 0 none, 1 green, 2 yellow, 3 grey theme, 4 dark blue, 5 red
const GREEN: u32 = 1;
const YELLOW: u32 = 2;
const GREY: u32 = 3;
const BLUE: u32 = 4;
const RED: u32 = 5;
const INDEXED: u32 = 6;

fn styles() -> String {
    let rgb = |c: &str| {
        format!(
            r#"<fill><patternFill patternType="solid"><fgColor rgb="{c}"/></patternFill></fill>"#
        )
    };
    let fills = format!(
        concat!(
            r#"<fill><patternFill patternType="none"/></fill><fill><patternFill "#,
            r#"patternType="gray125"/></fill>{}{}<fill><patternFill patternType="solid">"#,
            r#"<fgColor theme="0" tint="-0.14999847407452621"/></patternFill></fill>{}{}"#,
        ),
        rgb("FF92D050"),
        rgb("FFFFFF00"),
        rgb("FF1F4E78"),
        rgb("FFFF0000"),
    ) + r#"<fill><patternFill patternType="solid"><fgColor indexed="64"/></patternFill></fill>"#;
    let xf = |id: u32| format!(r#"<xf numFmtId="0" fontId="0" fillId="{id}" borderId="0"/>"#);
    let xfs: String = [0, 2, 3, 4, 5, 6, 7].map(xf).concat();
    format!(
        "<?xml version=\"1.0\"?><styleSheet xmlns=\"{NS}\"><fills count=\"8\">{fills}</fills>\
            <cellXfs count=\"7\">{xfs}</cellXfs></styleSheet>"
    )
}

/// Text cell (inline string) with style `s`.
fn t(r: &str, text: &str, s: u32) -> String {
    format!(r#"<c r="{r}" s="{s}" t="inlineStr"><is><t xml:space="preserve">{text}</t></is></c>"#)
}

fn empty(r: &str, s: u32) -> String {
    format!(r#"<c r="{r}" s="{s}"/>"#)
}

fn num(r: &str, v: &str) -> String {
    format!(r#"<c r="{r}"><v>{v}</v></c>"#)
}

/// Worksheet from cells in document order plus merge refs.
fn sheet(cells: &[String], merges: &[&str]) -> String {
    let mut rows = String::new();
    let mut open: Option<u32> = None;
    for c in cells {
        let r = c.split('"').nth(1).unwrap();
        let row: u32 = r
            .trim_start_matches(|ch: char| ch.is_ascii_alphabetic())
            .parse()
            .unwrap();
        if open != Some(row) {
            if open.is_some() {
                rows.push_str("</row>");
            }
            rows.push_str(&format!(r#"<row r="{row}">"#));
            open = Some(row);
        }
        rows.push_str(c);
    }
    if open.is_some() {
        rows.push_str("</row>");
    }
    let tail = if merges.is_empty() {
        String::new()
    } else {
        let m: String = merges
            .iter()
            .map(|r| format!(r#"<mergeCell ref="{r}"/>"#))
            .collect();
        format!(r#"<mergeCells count="{}">{m}</mergeCells>"#, merges.len())
    };
    sheet_xml(&rows, &tail)
}

fn title(n: usize) -> Vec<String> {
    vec![t("B2", &format!("Лист {}", n + 1), 0)]
}

/// Workbook with all seven sheets; `custom` replaces named sheets, others hold only a title.
fn book(dir: &Path, custom: &[(&str, String)]) -> std::path::PathBuf {
    let mut b = Book::new()
        .sheet("МП ПАТ", sheet(&[t("B2", "Оглавление", 0)], &[]))
        .styles(styles());
    for (i, name) in NAMES.iter().enumerate() {
        let xml = custom
            .iter()
            .find(|(n, _)| n == name)
            .map_or_else(|| sheet(&title(i), &[]), |(_, x)| x.clone());
        b = b.sheet(name, xml);
    }
    b.write(dir)
}

fn parse_one(name: &'static str, xml: String) -> Result<Value, MatrixError> {
    let dir = tempfile::tempdir().unwrap();
    matrix::parse(&book(dir.path(), &[(name, xml)]))
}

fn blocks(v: &Value, id: &str) -> Value {
    let s = v["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap();
    s["blocks"].clone()
}

#[test]
fn table_with_row_and_col_merge() {
    let cells = vec![
        t("B2", "Заголовок", 0),
        t("B4", "A", BLUE),
        t("C4", "Wide", BLUE),
        empty("D4", BLUE),
        t("E4", "E", BLUE),
        t("B5", "x", 0),
        t("C5", "R", 0),
        t("D5", "d5", 0),
        t("E5", "e5", 0),
        t("B6", "y", 0),
        t("D6", "d6", 0),
        t("E6", "e6", 0),
        t("B7", "z", 0),
        t("D7", "d7", 0),
        t("E7", "e7", 0),
    ];
    let v = parse_one(MEDIA, sheet(&cells, &["C4:D4", "C5:C7"])).unwrap();
    let tab = &blocks(&v, "media")[0];
    assert_eq!(tab["kind"], "table");
    assert_eq!(tab["header_rows"], 1);
    assert_eq!(
        tab["rows"],
        json!([
            [{"text":"A"},{"text":"Wide","colspan":2},{"text":"E"}],
            [{"text":"x"},{"text":"R","rowspan":3},{"text":"d5"},{"text":"e5"}],
            [{"text":"y"},{"text":"d6"},{"text":"e6"}],
            [{"text":"z"},{"text":"d7"},{"text":"e7"}],
        ])
    );
}

fn merge_cells() -> Vec<String> {
    vec![
        t("B2", "Заголовок", 0),
        t("B4", "A", BLUE),
        t("C4", "Wide", BLUE),
        empty("D4", BLUE),
        t("B5", "x", 0),
        t("C5", "R", 0),
        t("D5", "d5", 0),
        t("C6", "r6", 0),
        t("D6", "d6", 0),
    ]
}

#[test]
fn text_hidden_under_a_merge_is_reported() {
    let cells = vec![
        t("B2", "Заголовок", 0),
        t("B4", "A", 0),
        t("C4", "kept", 0),
        t("D4", "lost", 0),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = book(dir.path(), &[(MEDIA, sheet(&cells, &["C4:D4"]))]);
    let (_, notes) = matrix::parse_with_notes(&path).unwrap();
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].contains(MEDIA) && notes[0].contains("D4"),
        "{notes:?}"
    );
}

#[test]
fn reversed_merge_is_normalised() {
    let ok = parse_one(MEDIA, sheet(&merge_cells(), &["C4:D4", "C5:C6"])).unwrap();
    let reversed = parse_one(MEDIA, sheet(&merge_cells(), &["D4:C4", "C6:C5"])).unwrap();
    assert_eq!(blocks(&reversed, "media"), blocks(&ok, "media"));
    assert_eq!(blocks(&ok, "media")[0]["rows"][0][1]["colspan"], 2);
}

#[test]
fn unparsable_merge_ref_is_an_error() {
    for bad in ["", "AAAAAAAA1:B2", "A-1:B2", "B2:", "A0:B2"] {
        let err = parse_one(MEDIA, sheet(&merge_cells(), &[bad])).unwrap_err();
        assert!(
            matches!(&err, MatrixError::Xlsx(XlsxError::BadMergeRef(r)) if r == bad),
            "{bad}: {err}"
        );
    }
}

#[test]
fn sheet_wide_merge_is_cheap() {
    let cells = vec![t("B2", "Заголовок", 0)];
    let v = parse_one(MEDIA, sheet(&cells, &["B2:XFD1048576"])).unwrap();
    assert_eq!(blocks(&v, "media"), json!([]));
}

#[test]
fn heading_and_note_blocks() {
    let cells = vec![
        t("B2", "Заголовок", 0),
        t("B4", "Подзаголовок", 0),
        t("C5", "  \n ", 0), // whitespace only: still a blank row
        t("B6", "a", 0),
        t("C6", "b", 0),
        t("B8", "* сноска", 0),
    ];
    let v = parse_one(MEDIA, sheet(&cells, &[])).unwrap();
    let b = blocks(&v, "media");
    assert_eq!(b[0], json!({"kind":"heading","text":"Подзаголовок"}));
    assert_eq!(b[1]["kind"], "table");
    assert_eq!(b[1]["header_rows"], 0);
    assert_eq!(b[2], json!({"kind":"note","text":"* сноска"}));
    assert_eq!(v["sheets"][0]["title"], "Заголовок");
}

#[test]
fn note_directly_under_table_is_separate() {
    let cells = vec![
        t("B2", "Заголовок", 0),
        t("B4", "a", 0),
        t("C4", "b", 0),
        t("F5", "* сноска", 0),
    ];
    let v = parse_one(MEDIA, sheet(&cells, &[])).unwrap();
    let b = blocks(&v, "media");
    assert_eq!(b[0]["rows"], json!([[{"text":"a"},{"text":"b"}]]));
    assert_eq!(b[1], json!({"kind":"note","text":"* сноска"}));
}

/// Blocks of «media» with `b4` (styled `b4_style`) above two header rows
/// (`h1 h2`) and one data row.
fn media_blocks(b4: &str, b4_style: u32) -> Value {
    let cells = vec![
        t("B2", "Заголовок", 0),
        t("B4", b4, b4_style),
        t("B5", "h1", BLUE),
        t("C5", "h2", BLUE),
        t("B6", "a", 0),
        t("C6", "b", 0),
    ];
    blocks(&parse_one(MEDIA, sheet(&cells, &[])).unwrap(), "media")
}

#[test]
fn lone_label_above_header_row_is_a_heading() {
    let b = media_blocks("ЖПАТ", 0);
    assert_eq!(b[0], json!({"kind":"heading","text":"ЖПАТ"}));
    assert_eq!(b[1]["header_rows"], 1);
    assert_eq!(b[1]["rows"].as_array().unwrap().len(), 2);
}

#[test]
fn single_cell_first_header_row_stays_in_its_table() {
    // Two header rows, the first with one cell: not a heading above a table.
    let b = media_blocks("Группа", BLUE);
    assert_eq!(b.as_array().unwrap().len(), 1, "{b}");
    assert_eq!(b[0]["header_rows"], 2);
    assert_eq!(b[0]["rows"].as_array().unwrap().len(), 3);
}

#[test]
fn regions_tables_separated_by_a_heading_stay_apart() {
    let cells = vec![
        t("B2", "2 Заголовок", 0),
        t("B4", "Констр.", BLUE),
        t("C4", "Допустимость", BLUE),
        t("B5", "Сред", BLUE),
        t("C5", "ХМАО", BLUE),
        t("B7", "Группа", 0),
        t("C7", "зелёный", GREEN),
        t("B10", "Вторая таблица", 0),
        t("B12", "Констр.", BLUE),
        t("C12", "Допустимость", BLUE),
        t("B13", "Сред", BLUE),
        t("C13", "Томск", BLUE),
        t("B14", "Группа", 0),
        t("C14", "жёлтый", YELLOW),
    ];
    let v = parse_one(REGIONS, sheet(&cells, &[])).unwrap();
    let b = blocks(&v, "regions");
    let kinds: Vec<&str> = b
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["table", "heading", "table"], "{b}");
    assert_eq!(
        b[0]["rows"].as_array().unwrap().len(),
        3,
        "blank row 6 is not a row"
    );
    assert_eq!(b[2]["rows"].as_array().unwrap().len(), 3);
}

fn regions_cells() -> Vec<String> {
    vec![
        t("B2", "2 Заголовок\nвторая строка", 0),
        t("B4", "Констр.", BLUE),
        t("C4", "Допустимость", BLUE),
        empty("D4", BLUE),
        t("C5", "ХМАО", BLUE),
        t("D5", "Томск", BLUE),
        t("B7", "Группа", 0),
        t("C7", "зелёный", GREEN),
        t("D7", "жёлтый", YELLOW),
        t("C8", "серый", GREY),
        t("D8", "без", 0),
    ]
}

#[test]
fn regions_tone_from_fill() {
    let m = ["B4:B5", "C4:D4", "B7:B8"];
    let v = parse_one(REGIONS, sheet(&regions_cells(), &m)).unwrap();
    let b = blocks(&v, "regions");
    assert_eq!(b.as_array().unwrap().len(), 1);
    assert_eq!(b[0]["header_rows"], 2);
    let rows = b[0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4, "blank row 6 is not a row");
    assert_eq!(rows[0][0], json!({"text":"Констр.","rowspan":2}));
    assert_eq!(rows[0][1], json!({"text":"Допустимость","colspan":2}));
    assert!(
        rows[1][0].get("tone").is_none(),
        "header fill gives no tone"
    );
    assert_eq!(rows[2][1], json!({"text":"зелёный","tone":"good"}));
    assert_eq!(rows[2][2], json!({"text":"жёлтый","tone":"conditional"}));
    assert_eq!(rows[3][0], json!({"text":"серый","tone":"bad"}));
    assert_eq!(rows[3][1], json!({"text":"без"}));
}

#[test]
fn unknown_fill_on_regions_data_is_error() {
    let mut cells = regions_cells();
    cells[10] = t("D8", "красный", RED);
    let m = ["B4:B5", "C4:D4", "B7:B8"];
    let err = parse_one(REGIONS, sheet(&cells, &m)).unwrap_err();
    assert!(
        matches!(&err, MatrixError::UnknownFill { cell, .. } if cell == "D8"),
        "{err}"
    );
}

#[test]
fn indexed_or_unknown_style_on_regions_data_is_error() {
    let m = ["B4:B5", "C4:D4", "B7:B8"];
    for style in [INDEXED, 99] {
        let mut cells = regions_cells();
        cells[10] = t("D8", "цвет", style);
        let err = parse_one(REGIONS, sheet(&cells, &m)).unwrap_err();
        assert!(
            matches!(&err, MatrixError::UnknownFill { cell, .. } if cell == "D8"),
            "style {style}: {err}"
        );
    }
}

#[test]
fn fill_ignored_on_other_sheets() {
    let cells = vec![
        t("B2", "Заголовок", 0),
        t("B4", "h", 0),
        t("B5", "зелёный", GREEN),
        t("B6", "красный", RED),
    ];
    let v = parse_one(REQUIREMENTS, sheet(&cells, &[])).unwrap();
    let rows = &blocks(&v, "requirements")[0]["rows"];
    assert_eq!(
        rows,
        &json!([[{"text":"h"}],[{"text":"зелёный"}],[{"text":"красный"}]])
    );
}

#[test]
fn numeric_cell_becomes_text() {
    let cells = vec![
        t("B2", "Заголовок", 0),
        t("B4", "a", 0),
        num("C4", "12.5"),
        num("B5", "7"),
        t("C5", "b", 0),
    ];
    let v = parse_one(MEDIA, sheet(&cells, &[])).unwrap();
    let rows = &blocks(&v, "media")[0]["rows"];
    assert_eq!(
        rows,
        &json!([[{"text":"a"},{"text":"12.5"}],[{"text":"7"},{"text":"b"}]])
    );
}

#[test]
fn missing_sheet_is_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet(MEDIA, sheet(&title(0), &[]))
        .styles(styles())
        .write(dir.path());
    let err = matrix::parse(&path).unwrap_err();
    assert!(matches!(err, MatrixError::Xlsx(XlsxError::SheetNotFound(n)) if n == NAMES[1]));
}

#[tokio::test]
async fn import_matrix_replaces_previous() {
    let dir = tempfile::tempdir().unwrap();
    let path = book(dir.path(), &[]);
    let (_container, url) = testkit::postgres().await;
    let store = Store::new(PgPoolOptions::new().connect(&url).await.unwrap());

    catalog_import::import_matrix(&store, &path, "first")
        .await
        .unwrap();
    catalog_import::import_matrix(&store, &path, "second")
        .await
        .unwrap();
    let doc = store.matrix().await.unwrap();
    assert_eq!(doc.source, "second");
    assert_eq!(doc.data, matrix::parse(&path).unwrap());

    let err = catalog_import::import_matrix(&store, &dir.path().join("nope.xlsx"), "x")
        .await
        .unwrap_err();
    assert!(matches!(err, ImportError::Matrix(_)), "{err}");
}

#[tokio::test]
async fn cli_run_replaces_the_matrix_and_names_a_failure() {
    let dir = tempfile::tempdir().unwrap();
    let (_container, url) = testkit::postgres().await;
    let store = Store::new(PgPoolOptions::new().connect(&url).await.unwrap());
    let cli = |file| catalog_import::cli::Cli {
        file,
        source: "via cli".to_owned(),
        activate: false,
        matrix: true,
    };

    let (line, _) = catalog_import::cli::run(&cli(book(dir.path(), &[])), &store)
        .await
        .unwrap();
    assert_eq!(line, "matrix replaced");
    assert_eq!(store.matrix().await.unwrap().source, "via cli");

    let err = catalog_import::cli::run(&cli(dir.path().join("nope.xlsx")), &store)
        .await
        .unwrap_err();
    assert_eq!(err.to_string(), "matrix import failed");
}
