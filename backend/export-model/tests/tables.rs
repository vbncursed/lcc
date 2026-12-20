#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use std::collections::BTreeMap;

use export_model::tables::{
    MAX_CELLS, MAX_PART_BYTES, MAX_PART_ROWS, PART_CHUNK, SCHEMA_VERSION, from_rows, to_rows,
};
use export_model::{
    CellClass, ExportTemplate, Manifest, ManifestCell, ManifestSheet, ScrubRules, ValueType,
};
use serde_json::json;

fn template() -> ExportTemplate {
    let big: Vec<u8> = (0..PART_CHUNK * 2 + 7).map(|i| (i % 251) as u8).collect();
    ExportTemplate {
        parts: BTreeMap::from([
            ("xl/big.bin".to_owned(), big),
            ("xl/small.xml".to_owned(), b"<a/>".to_vec()),
            ("xl/empty".to_owned(), Vec::new()),
            ("xl/worksheets/sheet1.xml".to_owned(), b"<s1/>".to_vec()),
            ("xl/worksheets/sheet2.xml".to_owned(), b"<s2/>".to_vec()),
        ]),
        manifest: Manifest {
            sheets: vec![
                ManifestSheet {
                    name: "S".to_owned(),
                    part_path: "xl/worksheets/sheet1.xml".to_owned(),
                    deleted_rows: vec![4, 9].try_into().unwrap(),
                    cells: vec![
                        ManifestCell {
                            addr: "A1".to_owned(),
                            class: CellClass::FormulaDerived,
                            formula: Some("'X'!A1+1".to_owned()),
                            value_type: ValueType::Number,
                            has_cached_value: false,
                            blanked: true,
                        },
                        ManifestCell {
                            addr: "B2".to_owned(),
                            class: CellClass::Constant,
                            formula: None,
                            value_type: ValueType::Text,
                            has_cached_value: true,
                            blanked: false,
                        },
                    ],
                },
                ManifestSheet {
                    name: "Empty".to_owned(),
                    part_path: "xl/worksheets/sheet2.xml".to_owned(),
                    deleted_rows: export_model::DeletedRows::default(),
                    cells: vec![],
                },
            ],
        },
        scrub: ScrubRules::new(vec!["Hidden".to_owned()]),
    }
}

#[test]
fn rows_roundtrip_and_split_big_parts() {
    let t = template();
    let (tpl, cells) = to_rows(&t);
    let big: Vec<_> = tpl.iter().filter(|r| r["path"] == "xl/big.bin").collect();
    assert_eq!(big.len(), 3);
    assert!(big.iter().enumerate().all(|(i, r)| r["part"] == i));
    assert!(
        tpl.iter()
            .filter(|r| r["path"] == "xl/small.xml")
            .all(|r| r.get("part").is_none())
    );
    assert_eq!(cells[0]["class"], "derived");
    assert!(cells[1].get("formula").is_none());
    assert_eq!(from_rows(&tpl, &cells).unwrap(), t);
}

#[test]
fn a_duplicate_sheet_is_reported_before_its_bad_deleted_rows() {
    let (mut tpl, cells) = to_rows(&template());
    let manifest = tpl.iter_mut().find(|r| r["path"] == "__manifest").unwrap();
    let first = manifest["sheets"][0].clone();
    let mut again = first.clone();
    again["deleted_rows"] = json!([9, 4]);
    manifest["sheets"] = json!([first, again]);
    let why = from_rows(&tpl, &cells).unwrap_err().to_string();
    assert!(why.contains("duplicate sheet"), "{why}");
}

#[test]
fn malformed_rows_are_errors() {
    let (tpl, cells) = to_rows(&template());
    let without =
        |path: &str| -> Vec<_> { tpl.iter().filter(|r| r["path"] != path).cloned().collect() };
    assert!(from_rows(&without("__scrub"), &cells).is_err());
    assert!(from_rows(&without("__manifest"), &cells).is_err());
    // A missing middle chunk.
    let mut gap = tpl.clone();
    gap.retain(|r| r["part"] != 1);
    assert!(from_rows(&gap, &cells).is_err());
    // A duplicated row.
    let mut dup = tpl.clone();
    dup.push(tpl[0].clone());
    assert!(from_rows(&dup, &cells).is_err());
    // Bad base64.
    let mut b64 = tpl.clone();
    b64.push(json!({"path": "x", "b64": "***"}));
    assert!(from_rows(&b64, &cells).is_err());
    // A whole row next to a part row.
    let mut mixed = tpl.clone();
    mixed.push(json!({"path": "xl/small.xml", "part": 0, "b64": ""}));
    assert!(from_rows(&mixed, &cells).is_err());
    // Bad cells.
    for bad in [
        json!({
            "sheet": "S",
            "addr": "A1",
            "class": "nope",
            "type": "number",
            "has_cached_value": true,
            "blanked": false
        }),
        json!({
            "sheet": "Z",
            "addr": "A1",
            "class": "constant",
            "type": "number",
            "has_cached_value": true,
            "blanked": false
        }),
        json!({
            "sheet": "S",
            "addr": "A1",
            "class": "constant",
            "type": "number",
            "blanked": false
        }),
        json!({
            "sheet": "S",
            "addr": "A1",
            "class": "constant",
            "type": "weird",
            "has_cached_value": true,
            "blanked": false
        }),
    ] {
        assert!(from_rows(&tpl, &[bad]).is_err());
    }
}

// --- semantic validation and caps -------------------------------------------

fn rows() -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    to_rows(&template())
}

fn err(tpl: &[serde_json::Value], cells: &[serde_json::Value]) -> String {
    from_rows(tpl, cells).unwrap_err().to_string()
}

fn cell_row(sheet: &str, addr: &str, class: &str, formula: Option<&str>) -> serde_json::Value {
    let mut row = json!({"sheet": sheet, "addr": addr, "class": class, "type": "number",
        "has_cached_value": true, "blanked": false});
    if let Some(f) = formula {
        row["formula"] = json!(f);
    }
    row
}

fn manifest_row(tpl: &mut [serde_json::Value]) -> &mut serde_json::Value {
    tpl.iter_mut().find(|r| r["path"] == "__manifest").unwrap()
}

#[test]
fn from_rows_rejects_unsafe_part_paths() {
    let (tpl, cells) = rows();
    for path in ["", "../x", "xl/../x", "a\\b", "/abs", "a\0b"] {
        let mut t = tpl.clone();
        t.push(json!({"path": path, "b64": ""}));
        assert!(err(&t, &cells).contains("unsafe part path"), "{path:?}");
    }
    let mut t = tpl.clone();
    manifest_row(&mut t)["sheets"][0]["part_path"] = json!("../sheet.xml");
    assert!(err(&t, &cells).contains("unsafe part path"));
}

#[test]
fn from_rows_rejects_duplicate_sheet_names() {
    let (mut tpl, cells) = rows();
    let m = manifest_row(&mut tpl);
    m["sheets"][1]["name"] = json!("S");
    assert!(err(&tpl, &cells).contains("duplicate sheet"));
}

#[test]
fn from_rows_rejects_duplicate_cells() {
    let (tpl, mut cells) = rows();
    cells.push(cells[1].clone());
    assert!(err(&tpl, &cells).contains("duplicate cell"));
}

#[test]
fn from_rows_rejects_manifest_part_missing_from_parts() {
    let (mut tpl, cells) = rows();
    tpl.retain(|r| r["path"] != "xl/worksheets/sheet2.xml");
    assert!(err(&tpl, &cells).contains("is not stored"));
}

#[test]
fn from_rows_rejects_cells_of_unlisted_sheets() {
    let (tpl, mut cells) = rows();
    cells.push(cell_row("Nope", "A1", "constant", None));
    assert!(err(&tpl, &cells).contains("unlisted sheet"));
}

#[test]
fn from_rows_rejects_formula_that_disagrees_with_class() {
    let (tpl, cells) = rows();
    for bad in [
        cell_row("S", "Z1", "constant", Some("1+1")),
        cell_row("S", "Z1", "derived", None),
        cell_row("S", "Z1", "self_contained", None),
        cell_row("S", "Z1", "external", None),
    ] {
        let mut c = cells.clone();
        c.push(bad);
        assert!(err(&tpl, &c).contains("does not fit class"));
    }
    // The importer's own shapes stay valid: an external cell carries its text.
    let mut c = cells.clone();
    c.push(cell_row("S", "Z1", "external", Some("[1]Лист1!$A$1")));
    from_rows(&tpl, &c).unwrap();
}

#[test]
fn from_rows_rejects_unknown_schema_version() {
    let (tpl, cells) = rows();
    assert_eq!(SCHEMA_VERSION, 1);
    for version in [Some(json!(2)), Some(json!("1")), Some(json!(null)), None] {
        let mut t = tpl.clone();
        let m = manifest_row(&mut t).as_object_mut().unwrap();
        match version {
            Some(v) => m.insert("schema_version".to_owned(), v),
            None => m.remove("schema_version"),
        };
        assert!(err(&t, &cells).contains("unsupported export table version"));
    }
}

#[test]
fn from_rows_rejects_template_without_cells() {
    let (tpl, _) = rows();
    assert!(err(&tpl, &[]).contains("no cells"));
}

#[test]
fn from_rows_rejects_too_many_cells() {
    let (tpl, mut cells) = rows();
    let extra = cell_row("S", "Z1", "constant", None);
    cells.resize(MAX_CELLS + 1, extra);
    assert!(err(&tpl, &cells).contains("more than"));
}

#[test]
fn from_rows_rejects_too_many_part_rows() {
    let (mut tpl, cells) = rows();
    for i in 0..=MAX_PART_ROWS {
        tpl.push(json!({"path": format!("p/{i}"), "b64": ""}));
    }
    assert!(err(&tpl, &cells).contains("part rows"));
}

fn chunk_rows(path: &str, bytes: usize) -> Vec<serde_json::Value> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let chunk = STANDARD.encode(vec![0u8; PART_CHUNK]);
    let full = bytes / PART_CHUNK;
    let mut out: Vec<_> = (0..full)
        .map(|n| json!({"path": path, "part": n, "b64": chunk}))
        .collect();
    let rest = bytes % PART_CHUNK;
    if rest > 0 {
        out.push(json!({"path": path, "part": full, "b64": STANDARD.encode(vec![0u8; rest])}));
    }
    out
}

#[test]
fn from_rows_rejects_oversized_part() {
    let (mut tpl, cells) = rows();
    tpl.extend(chunk_rows("big", MAX_PART_BYTES));
    from_rows(&tpl, &cells).unwrap(); // exactly at the cap is fine
    tpl.extend(chunk_rows("bigger", MAX_PART_BYTES + 1));
    assert!(err(&tpl, &cells).contains("bigger"));
}

#[test]
fn from_rows_rejects_oversized_total() {
    let (mut tpl, cells) = rows();
    for i in 0..5 {
        tpl.extend(chunk_rows(&format!("big{i}"), MAX_PART_BYTES));
    }
    // 5 x 16 MiB plus the small parts is over 64 MiB, in under 1,000 rows.
    assert!(err(&tpl, &cells).contains("together"));
}

#[test]
fn deleted_rows_map_both_ways() {
    use export_model::{source_row, template_row};
    let gone = [4, 9];
    let template: Vec<_> = (1..=10).map(|r| template_row(&gone, r)).collect();
    assert_eq!(
        template,
        [
            Some(1),
            Some(2),
            Some(3),
            None,
            Some(4),
            Some(5),
            Some(6),
            Some(7),
            None,
            Some(8)
        ]
    );
    assert_eq!(
        (1..=8).map(|r| source_row(&gone, r)).collect::<Vec<_>>(),
        [1, 2, 3, 5, 6, 7, 8, 10]
    );
}

// --- boundaries --------------------------------------------------------------

#[test]
fn part_numbers_may_be_whole_floats_only() {
    let t = template();
    let (mut tpl, cells) = to_rows(&t);
    for r in &mut tpl {
        if let Some(n) = r.get("part").and_then(serde_json::Value::as_u64) {
            r["part"] = json!(f64::from(u32::try_from(n).unwrap()));
        }
    }
    assert_eq!(from_rows(&tpl, &cells).unwrap(), t);
    for bad in [json!(1.5), json!(-1.0), json!(1e10)] {
        let mut t = tpl.clone();
        t.push(json!({"path": "x", "part": bad, "b64": ""}));
        assert!(err(&t, &cells).contains("part is not a number"), "{bad}");
    }
}

#[test]
fn caps_are_inclusive_for_cells_and_part_rows() {
    let (tpl, _) = rows();
    let cells: Vec<_> = (0..MAX_CELLS)
        .map(|i| cell_row("S", &format!("A{}", i + 1), "constant", None))
        .collect();
    from_rows(&tpl, &cells).unwrap();
    let (mut tpl, cells) = rows();
    let extra = MAX_PART_ROWS + 2 - tpl.len();
    for i in 0..extra {
        tpl.push(json!({"path": format!("p/{i}"), "b64": ""}));
    }
    assert_eq!(tpl.len(), MAX_PART_ROWS + 2);
    from_rows(&tpl, &cells).unwrap();
    tpl.push(json!({"path": "p/last", "b64": ""}));
    assert!(err(&tpl, &cells).contains("part rows"));
}

/// Rows with only the two sheet parts (empty) plus the given whole-row parts.
fn rows_with_whole_parts(parts: &[(&str, String)]) -> Vec<serde_json::Value> {
    let (tpl, _) = rows();
    let mut out: Vec<_> = tpl
        .into_iter()
        .filter(|r| r["path"].as_str().is_some_and(|p| p.starts_with("__")))
        .collect();
    for sheet in ["xl/worksheets/sheet1.xml", "xl/worksheets/sheet2.xml"] {
        out.push(json!({"path": sheet, "b64": ""}));
    }
    for (path, b64) in parts {
        out.push(json!({"path": path, "b64": b64}));
    }
    out
}

fn zeros_b64(n: usize) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    STANDARD.encode(vec![0u8; n])
}

#[test]
fn part_and_total_caps_are_inclusive_and_checked_before_decoding() {
    use export_model::tables::MAX_TOTAL_BYTES;
    let (_, cells) = rows();
    let full = zeros_b64(MAX_PART_BYTES);
    let four: Vec<_> = ["a", "b", "c", "d"].map(|p| (p, full.clone())).into();
    // One part of exactly the cap, and all parts exactly at the total cap.
    from_rows(&rows_with_whole_parts(&four[..1]), &cells).unwrap();
    assert_eq!(4 * MAX_PART_BYTES, MAX_TOTAL_BYTES);
    let t = from_rows(&rows_with_whole_parts(&four), &cells).unwrap();
    assert_eq!(
        t.parts.values().map(Vec::len).sum::<usize>(),
        MAX_TOTAL_BYTES
    );
    // One byte more in total.
    let mut over = four.clone();
    over.push(("e", zeros_b64(1)));
    assert!(err(&rows_with_whole_parts(&over), &cells).contains("together"));
    // Too big by size alone: rejected on the length, before the text is decoded.
    let junk = "*".repeat(MAX_PART_BYTES / 3 * 4 + 8);
    let e = err(&rows_with_whole_parts(&[("j", junk.clone())]), &cells);
    assert!(e.contains("larger than"), "{e}");
    let mut over = four;
    over.push(("e", "****".to_owned()));
    let e = err(&rows_with_whole_parts(&over), &cells);
    assert!(e.contains("together"), "{e}");
}
