#![allow(clippy::unwrap_used)] // why: test fixtures

use std::collections::BTreeMap;

use export_model::{DeletedRows, ExportTemplate, Manifest, ManifestSheet, ScrubRules};
use serde_json::json;

use crate::legacy_format::recover;

fn template(sheet: &str) -> ExportTemplate {
    ExportTemplate {
        parts: BTreeMap::from([
            ("xl/styles.xml".into(), b"<styleSheet><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"10\"/></cellXfs></styleSheet>".to_vec()),
            ("xl/worksheets/sheet1.xml".into(), sheet.as_bytes().to_vec()),
        ]),
        manifest: Manifest { sheets: vec![ManifestSheet {
            name: "2. Модель".into(), part_path: "xl/worksheets/sheet1.xml".into(),
            cells: vec![], deleted_rows: DeletedRows::new(vec![2, 4]).unwrap(),
        }] },
        scrub: ScrubRules::default(),
    }
}

#[test]
fn restores_shifted_scalar_override_and_series_without_changing_existing() {
    let mut schema = json!({"fields": [
        {"row": 5, "kind":"number", "mode":"input"},
        {"row": 6, "kind":"number", "mode":"override"},
        {"row": 7, "kind":"number", "mode":"series"},
        {"row": 2, "kind":"number", "mode":"input"},
        {"row": 5, "kind":"number", "mode":"input", "number_format":"number"},
        {"row": 5, "kind":"text", "mode":"input"}
    ]});
    let sheet = r#"<worksheet><sheetData><row><c r="C3" s="1"/><c r="C4"/><c r="D4" s="1"/><c r="C6" s="1"/><c r="D6" s="1"/><c r="E6" s="1"/><c r="F6" s="1"/><c r="G6" s="1"/><c r="H6" s="1"/><c r="I6" s="1"/><c r="J6" s="1"/><c r="K6" s="1"/><c r="L6" s="1"/></row></sheetData></worksheet>"#;
    recover(&mut schema, Some(&template(sheet)));
    let fields = schema["fields"].as_array().unwrap();
    for field in fields.iter().take(3) {
        assert_eq!(field["number_format"], "percent");
    }
    assert_eq!(fields[3]["number_format"], "unknown");
    assert_eq!(fields[4]["number_format"], "number");
    assert!(fields[5].get("number_format").is_none());
}

#[test]
fn missing_corrupt_and_mixed_formats_are_unknown() {
    let original = json!({"fields":[{"row":5,"kind":"number","mode":"series"}]});
    for sheet in [
        "<worksheet>",
        r#"<worksheet><c r="C4" s="1"/><c r="D4"/></worksheet>"#,
    ] {
        let mut schema = original.clone();
        recover(&mut schema, Some(&template(sheet)));
        assert_eq!(schema["fields"][0]["number_format"], "unknown");
    }
    let mut schema = original;
    recover(&mut schema, None);
    assert_eq!(schema["fields"][0]["number_format"], "unknown");
}
