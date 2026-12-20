//! The export template through the catalog: importer encoding -> Postgres ->
//! snapshot -> `CalcModel`. Needs Docker (testcontainers).
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]
#![allow(clippy::excessive_nesting)] // why: test code

mod common;

use std::collections::BTreeMap;

use calc::model::CalcModel;
use catalog::store::Store;
use catalog_import::export_tables;
use common::{mini_tables, snapshot_of};
use export_model::tables::PART_CHUNK;
use export_model::{
    CellClass, ExportTemplate, Manifest, ManifestCell, ManifestSheet, ScrubRules, ValueType,
};
use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use testcontainers_modules::postgres::Postgres;

fn cell(addr: &str, class: CellClass, formula: Option<&str>) -> ManifestCell {
    ManifestCell {
        addr: addr.to_owned(),
        class,
        formula: formula.map(str::to_owned),
        value_type: ValueType::Number,
        has_cached_value: formula.is_some(),
        blanked: false,
    }
}

/// A template with a part larger than one row and non-ASCII names.
fn template() -> ExportTemplate {
    let big: Vec<u8> = (0..PART_CHUNK + 1000)
        .map(|i| (i * 7 % 256) as u8)
        .collect();
    ExportTemplate {
        parts: BTreeMap::from([
            ("xl/media/image1.png".to_owned(), big),
            ("xl/worksheets/sheet3.xml".to_owned(), b"<sheet/>".to_vec()),
            (
                "xl/workbook.xml".to_owned(),
                "<workbook>Модель</workbook>".as_bytes().to_vec(),
            ),
        ]),
        manifest: Manifest {
            sheets: vec![ManifestSheet {
                name: "2. Модель".to_owned(),
                part_path: "xl/worksheets/sheet3.xml".to_owned(),
                deleted_rows: vec![6].try_into().unwrap(),
                cells: vec![
                    cell("C18", CellClass::FormulaDerived, Some("Нормативы!B4*2")),
                    cell("D5", CellClass::Constant, None),
                    cell("E7", CellClass::FormulaSelfContained, Some("C18+1")),
                ],
            }],
        },
        scrub: ScrubRules::new(vec!["Нормативы".to_owned()]),
    }
}

async fn store() -> (testcontainers::ContainerAsync<Postgres>, Store) {
    let (container, url) = testkit::postgres().await;
    let store = Store::new(PgPoolOptions::new().connect(&url).await.unwrap());
    store.migrate().await.unwrap();
    (container, store)
}

#[tokio::test]
async fn export_tables_survive_snapshot_roundtrip() {
    let t = template();
    let mut tables = mini_tables();
    tables.extend(export_tables::tables(&t));
    let (_container, store) = store().await;
    let v = store
        .create_version("test", json!({"fields": []}), tables, true)
        .await
        .unwrap();
    let snap = store.snapshot(Some(v)).await.unwrap();
    let model = CalcModel::from_snapshot(&snapshot_of(&snap.tables)).unwrap();
    let got = model.export_template().unwrap();
    assert_eq!(got.parts, t.parts);
    assert_eq!(got.manifest, t.manifest);
    assert_eq!(got.scrub, t.scrub);
    assert_eq!(got, &t);
    // `from_tables` agrees, and the calculation is unaffected.
    let direct = CalcModel::from_tables(&snap.tables).unwrap();
    assert_eq!(direct.export_template().unwrap(), &t);
}
