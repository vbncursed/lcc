#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use catalog::{error::CatalogError, service::CatalogGrpc, store::Store};
use proto::catalog::v1::{VersionRef, catalog_service_server::CatalogService};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use testcontainers::ContainerAsync;
use testcontainers_modules::postgres::Postgres;
use tonic::{Code, Request};

struct Db {
    // Keeps the container alive for the duration of the test.
    _container: ContainerAsync<Postgres>,
    pool: sqlx::PgPool,
    store: Store,
}

async fn db() -> Db {
    let (container, url) = testkit::postgres().await;
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    let store = Store::new(pool.clone());
    store.migrate().await.unwrap();
    Db {
        _container: container,
        pool,
        store,
    }
}

fn tables(n: i64) -> BTreeMap<String, Vec<Value>> {
    BTreeMap::from([
        (
            "norms".to_owned(),
            vec![
                json!({"id": "a", "price": "1.10"}),
                json!({"id": "b", "n": n}),
            ],
        ),
        ("rates".to_owned(), vec![json!({"vat": "0.20"})]),
    ])
}

#[tokio::test]
async fn create_version_then_read_snapshot_roundtrips_rows() {
    let db = db().await;
    let schema = json!({"fields": [{"id": "x"}]});
    let id = db
        .store
        .create_version("Excel, 06.2026", schema.clone(), tables(1), true)
        .await
        .unwrap();

    let snap = db.store.snapshot(Some(id)).await.unwrap();
    assert_eq!(snap.version, id);
    assert_eq!(snap.tables, tables(1));
    assert_eq!(db.store.snapshot(None).await.unwrap(), snap);
    assert_eq!(db.store.form_schema(None).await.unwrap().schema, schema);

    let grpc = CatalogGrpc::new(db.store.clone());
    let resp = grpc
        .get_snapshot(Request::new(VersionRef { version: None }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(resp.version, id);
    assert_eq!(resp.tables["norms"].rows.len(), 2);
    assert_eq!(resp.tables["rates"].rows.len(), 1);
}

#[tokio::test]
async fn unknown_version_returns_not_found() {
    let db = db().await;
    db.store
        .create_version("v1", json!({}), tables(1), true)
        .await
        .unwrap();

    let err = db.store.snapshot(Some(9999)).await.unwrap_err();
    assert!(matches!(err, CatalogError::VersionNotFound(9999)));

    let grpc = CatalogGrpc::new(db.store.clone());
    let status = grpc
        .get_snapshot(Request::new(VersionRef {
            version: Some(9999),
        }))
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::NotFound);
    let status = grpc
        .get_form_schema(Request::new(VersionRef {
            version: Some(9999),
        }))
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::NotFound);
}

#[tokio::test]
async fn no_active_version_is_failed_precondition() {
    let db = db().await;
    db.store
        .create_version("draft", json!({}), tables(1), false)
        .await
        .unwrap();
    let grpc = CatalogGrpc::new(db.store.clone());
    let status = grpc.get_active_version(Request::new(())).await.unwrap_err();
    assert_eq!(status.code(), Code::FailedPrecondition);
}

#[tokio::test]
async fn second_version_does_not_change_first() {
    let db = db().await;
    let v1 = db
        .store
        .create_version("v1", json!({"a": 1}), tables(1), true)
        .await
        .unwrap();
    let before = db.store.snapshot(Some(v1)).await.unwrap();
    let schema_before = db.store.form_schema(Some(v1)).await.unwrap();

    db.store
        .create_version("v2", json!({"a": 2}), tables(2), true)
        .await
        .unwrap();

    assert_eq!(db.store.snapshot(Some(v1)).await.unwrap(), before);
    assert_eq!(db.store.form_schema(Some(v1)).await.unwrap(), schema_before);
}

#[tokio::test]
async fn direct_update_of_rows_is_rejected_by_database() {
    let db = db().await;
    let v1 = db
        .store
        .create_version("v1", json!({"a": 1}), tables(1), true)
        .await
        .unwrap();

    for sql in [
        "UPDATE catalog_rows SET data = '{}'::jsonb",
        "DELETE FROM catalog_rows",
        "TRUNCATE catalog_rows",
        "UPDATE catalog_versions SET form_schema = '{}'::jsonb",
        "UPDATE catalog_versions SET source = 'x'",
        "DELETE FROM catalog_versions",
    ] {
        let err = sqlx::query(sql).execute(&db.pool).await.unwrap_err();
        assert!(err.to_string().contains("immutable"), "{sql}: {err}");
    }
    assert_eq!(db.store.snapshot(Some(v1)).await.unwrap().tables, tables(1));
}

#[tokio::test]
async fn direct_insert_into_existing_version_is_rejected_by_database() {
    let db = db().await;
    let v1 = db
        .store
        .create_version("v1", json!({"a": 1}), tables(1), true)
        .await
        .unwrap();
    let insert = "INSERT INTO catalog_rows (version_id, table_name, row_no, data) \
                  VALUES ($1, 'extra', 0, '{}'::jsonb)";

    // A second session (fresh pool connection) cannot add to a committed version.
    let err = sqlx::query(insert)
        .bind(v1)
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("immutable"), "{err}");

    // Not even in a transaction that re-activates (UPDATEs) the version.
    let mut tx = db.pool.begin().await.unwrap();
    sqlx::query("UPDATE catalog_versions SET active = true WHERE id = $1")
        .bind(v1)
        .execute(&mut *tx)
        .await
        .unwrap();
    let err = sqlx::query(insert)
        .bind(v1)
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("immutable"), "{err}");
    tx.rollback().await.unwrap();

    // create_version still works, and the new snapshot is complete.
    let v2 = db
        .store
        .create_version("v2", json!({}), tables(2), true)
        .await
        .unwrap();
    assert_eq!(db.store.snapshot(Some(v2)).await.unwrap().tables, tables(2));
    assert_eq!(db.store.snapshot(Some(v1)).await.unwrap().tables, tables(1));

    // ...and its rows are sealed as soon as the creating transaction ends.
    let err = sqlx::query(insert)
        .bind(v2)
        .execute(&db.pool)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("immutable"), "{err}");
}

#[tokio::test]
async fn activating_new_version_deactivates_previous() {
    let db = db().await;
    let v1 = db
        .store
        .create_version("v1", json!({}), tables(1), true)
        .await
        .unwrap();
    assert_eq!(db.store.active_version().await.unwrap().id, v1);

    let v2 = db
        .store
        .create_version("v2", json!({}), tables(2), true)
        .await
        .unwrap();
    assert_eq!(db.store.active_version().await.unwrap().id, v2);

    let versions = db.store.list_versions().await.unwrap();
    assert_eq!(
        versions
            .iter()
            .map(|v| (v.id, v.active))
            .collect::<Vec<_>>(),
        vec![(v2, true), (v1, false)]
    );
}

#[tokio::test]
async fn matrix_missing_is_failed_precondition() {
    let db = db().await;
    let grpc = CatalogGrpc::new(db.store.clone());
    let err = grpc.get_matrix(Request::new(())).await.unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
}

#[tokio::test]
async fn replace_matrix_twice_keeps_one_row() {
    let db = db().await;
    db.store
        .replace_matrix("first", json!({"sheets": [1]}))
        .await
        .unwrap();
    let first = db.store.matrix().await.unwrap();
    db.store
        .replace_matrix("second", json!({"sheets": [2]}))
        .await
        .unwrap();
    let second = db.store.matrix().await.unwrap();

    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM pat_matrix")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
    assert_eq!(second.source, "second");
    assert_eq!(second.data, json!({"sheets": [2]}));
    assert!(second.updated_at >= first.updated_at);

    let grpc = CatalogGrpc::new(db.store.clone());
    let resp = grpc
        .get_matrix(Request::new(()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(resp.source, "second");
    assert!(resp.updated_at.is_some() && resp.data.is_some());
}

#[tokio::test]
async fn replace_matrix_rejects_non_object() {
    let db = db().await;
    let err = db.store.replace_matrix("x", json!([1])).await.unwrap_err();
    assert!(matches!(err, CatalogError::InvalidData(_)));
}

#[tokio::test]
async fn legacy_formats_are_read_from_the_requested_version_only() {
    use export_model::{
        CellClass, DeletedRows, ExportTemplate, Manifest, ManifestCell, ManifestSheet, ScrubRules,
        ValueType,
    };

    fn template_tables(style: u8) -> BTreeMap<String, Vec<Value>> {
        let template = ExportTemplate {
            parts: BTreeMap::from([
                ("xl/styles.xml".into(), b"<styleSheet><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"10\"/></cellXfs></styleSheet>".to_vec()),
                ("xl/worksheets/sheet1.xml".into(), format!("<worksheet><sheetData><row><c r=\"C3\" s=\"{style}\"/></row></sheetData></worksheet>").into_bytes()),
            ]),
            manifest: Manifest { sheets: vec![ManifestSheet {
                name: "2. Модель".into(), part_path: "xl/worksheets/sheet1.xml".into(),
                deleted_rows: DeletedRows::new(vec![2,4]).unwrap(),
                cells: vec![ManifestCell { addr: "C3".into(), class: CellClass::Constant, formula: None,
                    value_type: ValueType::Number, has_cached_value: true, blanked: false }],
            }] },
            scrub: ScrubRules::default(),
        };
        let (parts, cells) = export_model::tables::to_rows(&template);
        BTreeMap::from([
            (export_model::tables::TEMPLATE_TABLE.into(), parts),
            (export_model::tables::CELLS_TABLE.into(), cells),
        ])
    }

    let db = db().await;
    let schema = json!({"fields":[{"id":"p5", "row":5, "kind":"number", "mode":"input"}]});
    let old = db
        .store
        .create_version("old", schema.clone(), template_tables(1), true)
        .await
        .unwrap();
    let new = db
        .store
        .create_version("new", schema.clone(), template_tables(0), true)
        .await
        .unwrap();
    assert_eq!(
        db.store.form_schema(Some(old)).await.unwrap().schema["fields"][0]["number_format"],
        "percent"
    );
    assert_eq!(
        db.store.form_schema(Some(new)).await.unwrap().schema["fields"][0]["number_format"],
        "number"
    );
    let stored: Value =
        sqlx::query_scalar("SELECT form_schema FROM catalog_versions WHERE id = $1")
            .bind(old)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(stored, schema);
    let missing = db
        .store
        .create_version("missing", schema, BTreeMap::new(), false)
        .await
        .unwrap();
    assert_eq!(
        db.store.form_schema(Some(missing)).await.unwrap().schema["fields"][0]["number_format"],
        "unknown"
    );
}
