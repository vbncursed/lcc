#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting, clippy::too_many_lines)] // why: test code

use std::path::{Path, PathBuf};

use catalog::store::Store;
use catalog_import::xlsx::XlsxError;
use catalog_import::{export_tables, form_schema, model, report::Report, xlsx};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use testcontainers_modules::postgres::Postgres;

mod support;
use support::{Book, NS, sheet_xml, styles_xml};

fn shared_strings() -> String {
    format!(
        "<?xml version=\"1.0\"?><sst xmlns=\"{NS}\"><si><t>1. ПАРАМЕТРЫ ОБЪЕКТА</t></si>\
            <si><t>Предприятие</t></si><si><t>Альфа &amp; Ко</t></si><si><t>Давление</t>\
            </si><si><t>Расчёт</t></si><si><t>Внешняя</t></si><si><t>Да</t></si><si><t>\
            Нет</t></si></sst>"
    )
}

fn model_sheet() -> String {
    sheet_xml(
        concat!(
            "\n",
            r#"<row r="6"><c r="P6" s="1" t="inlineStr"><is><t>ввод</t></is></c></row>"#,
            "\n",
            r#"<row r="8"><c r="P8" s="2" t="inlineStr"><is><t>справочник</t></is></c></row>"#,
            "\n",
            r#"<row r="15"><c r="A15" t="s"><v>0</v></c></row>"#,
            "\n",
            r#"<row r="16"><c r="A16"><v>1</v></c><c r="B16" t="s"><v>1</v></c><c r="C16" "#,
            r#"s="1" t="s"><v>2</v></c><c r="G16" t="inlineStr"><is><t>Подсказка</t></is></c>"#,
            r#"</row>"#,
            "\n",
            r#"<row r="17"><c r="A17"><v>2</v></c><c r="B17" t="s"><v>3</v></c><c r="C17" "#,
            r#"s="2"><v>40</v></c></row>"#,
            "\n",
            r#"<row r="18"><c r="A18"><v>3</v></c><c r="B18" t="s"><v>4</v></c><c r="C18" "#,
            r#"s="1"><f>Нормативы!B4*2</f><v>24691.357802469134</v></c></row>"#,
            "\n",
            r#"<row r="19"><c r="A19"><v>4</v></c><c r="B19" t="s"><v>5</v></c><c r="C19" "#,
            r#"s="1"><f>[1]Лист1!$A$1</f><v>7</v></c><c r="D19"/></row>"#,
            "\n",
        ),
        concat!(
            "\n",
            r#"<dataValidations count="0"/>"#,
            "\n",
            r#"<extLst><ext><x14:dataValidations "#,
            r#"xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" "#,
            r#"xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main" count="1">"#,
            r#"<x14:dataValidation type="list"><x14:formula1><xm:f>Нормативы!$B$2:$B$3</xm:f>"#,
            r#"</x14:formula1><xm:sqref>C16</xm:sqref></x14:dataValidation>"#,
            r#"</x14:dataValidations></ext></extLst>"#,
            "\n",
        ),
    )
}

fn norms_sheet() -> String {
    sheet_xml(
        r#"
<row r="2"><c r="B2" t="s"><v>6</v></c></row>
<row r="3"><c r="B3" t="s"><v>7</v></c></row>
<row r="4"><c r="B4"><v>12345.678901234567</v></c></row>
"#,
        "",
    )
}

fn write_mini(dir: &Path) -> PathBuf {
    Book::new()
        .sheet("2. Модель", model_sheet())
        .sheet("Нормативы", norms_sheet())
        .shared_strings(shared_strings())
        .styles(styles_xml(&["FFCCFFCC", "FFFFFFCC"], &[0, 2, 3]))
        .pad_model_sheets()
        .write(dir)
}

#[test]
fn extract_form_schema_returns_select_with_options() {
    let dir = tempfile::tempdir().unwrap();
    let wb = xlsx::open(&write_mini(dir.path())).unwrap();
    let mut report = Report::default();
    let schema = form_schema::extract(&wb, &mut report).unwrap();
    let fields = schema["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 4);

    let f = &fields[0];
    assert_eq!(f["id"], "p16");
    assert_eq!(f["group"], "1. ПАРАМЕТРЫ ОБЪЕКТА");
    assert_eq!(f["label"], "Предприятие");
    assert_eq!(f["kind"], "select");
    assert_eq!(f["options"], json!(["Да", "Нет"]));
    assert_eq!(f["initial"], "Альфа & Ко");
    assert_eq!(f["mode"], "input");
    assert_eq!(schema["schema_version"], 2);
    assert_eq!(f["hint"], "Подсказка");
    assert_eq!(fields[1]["kind"], "number");
    assert_eq!(fields[1]["initial"], "40");
    assert_eq!(fields[1]["mode"], "reference");
    assert_eq!(fields[1]["options"], json!([]));
}

#[test]
fn extract_model_keeps_typed_values_and_formulas() {
    let dir = tempfile::tempdir().unwrap();
    let wb = xlsx::open(&write_mini(dir.path())).unwrap();
    let mut report = Report::default();
    let t = model::extract(&wb, &mut report).unwrap();
    assert_eq!(
        t["Нормативы"],
        vec![
            json!({"_row": 2, "B": "Да"}),
            json!({"_row": 3, "B": "Нет"}),
            json!({"_row": 4, "B": 12_345.678_901_234_567}),
        ]
    );
    let model_rows = &t["2. Модель"];
    let c18 = model_rows.iter().find(|r| r["_row"] == 18).unwrap();
    assert_eq!(
        c18["C"],
        json!({"f": "Нормативы!B4*2", "v": 24_691.357_802_469_134})
    );
    // An external-workbook formula becomes its cached value and is reported.
    let c19 = model_rows.iter().find(|r| r["_row"] == 19).unwrap();
    assert_eq!(c19["C"], 7);
    assert_eq!(report.external_refs.len(), 1);
    assert_eq!(report.external_refs[0].cell, "C19");
    assert_eq!(report.external_refs[0].formula, "[1]Лист1!$A$1");
    assert_eq!(t.len(), model::MODEL_SHEETS.len());
}

#[test]
fn missing_model_sheet_fails_the_import() {
    let dir = tempfile::tempdir().unwrap();
    let path = Book::new()
        .sheet("2. Модель", model_sheet())
        .shared_strings(shared_strings())
        .styles(styles_xml(&["FFCCFFCC", "FFFFFFCC"], &[0, 2, 3]))
        .write(dir.path());
    let wb = xlsx::open(&path).unwrap();
    let mut report = Report::default();
    let err = model::extract(&wb, &mut report).unwrap_err();
    assert!(
        matches!(err, model::ModelError::Xlsx(XlsxError::SheetNotFound(_))),
        "{err}"
    );
}

#[tokio::test]
async fn import_twice_creates_two_versions() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_mini(dir.path());
    let (_container, url) = testkit::postgres().await;
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    let store = Store::new(pool);

    let (v1, _) = catalog_import::import(&store, &path, "first", true)
        .await
        .unwrap();
    let before = store.snapshot(Some(v1)).await.unwrap();
    let (v2, _) = catalog_import::import(&store, &path, "second", false)
        .await
        .unwrap();
    assert_ne!(v1, v2);

    let versions = store.list_versions().await.unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(store.active_version().await.unwrap().id, v1);
    assert_eq!(store.snapshot(Some(v1)).await.unwrap(), before);
    assert_eq!(
        store.snapshot(Some(v2)).await.unwrap().tables,
        before.tables
    );
    let schema: Value = store.form_schema(Some(v1)).await.unwrap().schema;
    assert_eq!(schema["fields"].as_array().unwrap().len(), 4);
    let snap = store.snapshot(Some(v1)).await.unwrap();
    assert_eq!(snap.tables["__binding"].len(), 4);
    assert_eq!(snap.tables["__results"].len(), 10);
    assert_eq!(snap.tables["Нормативы"][2]["B"], 12_345.678_901_234_567);
}

async fn fresh_store() -> (testcontainers::ContainerAsync<Postgres>, Store) {
    let (container, url) = testkit::postgres().await;
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    (container, Store::new(pool))
}

#[tokio::test]
async fn import_writes_export_tables_with_prefixed_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_mini(dir.path());
    let (_container, store) = fresh_store().await;
    let (v, _) = catalog_import::import(&store, &path, "mini", true)
        .await
        .unwrap();
    let snap = store.snapshot(Some(v)).await.unwrap();

    assert_eq!(export_tables::TEMPLATE_TABLE, "__export_template");
    assert_eq!(export_tables::CELLS_TABLE, "__export_cells");
    for name in [export_tables::TEMPLATE_TABLE, export_tables::CELLS_TABLE] {
        assert!(name.starts_with("__"));
        assert!(!snap.tables[name].is_empty(), "{name}");
    }

    let parts = &snap.tables[export_tables::TEMPLATE_TABLE];
    let part = |path: &str| parts.iter().find(|r| r["path"] == path);
    assert!(part("xl/workbook.xml").unwrap()["b64"].is_string());
    assert!(part("[Content_Types].xml").is_some());
    let scrub = part("__scrub").unwrap();
    assert!(
        scrub["json"]["removed_sheets"]
            .as_array()
            .unwrap()
            .contains(&json!("Нормативы"))
    );

    let cells = &snap.tables[export_tables::CELLS_TABLE];
    let c18 = cells
        .iter()
        .find(|r| r["sheet"] == "2. Модель" && r["addr"] == "C18")
        .unwrap();
    assert_eq!(c18["class"], "derived");
    assert_eq!(c18["formula"], "Нормативы!B4*2");
    assert_eq!(c18["type"], "number");
    assert_eq!(c18["has_cached_value"], true);
    assert_eq!(c18["blanked"], false);
    let c19 = cells.iter().find(|r| r["addr"] == "C19").unwrap();
    assert_eq!(c19["class"], "external");
    // The instruction sheet is a model sheet too (the empty passport has no rows).
    assert!(snap.tables.contains_key("0. Инструкция"));
}

fn pb_to_json(v: &prost_types::Value) -> Value {
    use prost_types::value::Kind;
    match &v.kind {
        None | Some(Kind::NullValue(_)) => Value::Null,
        Some(Kind::NumberValue(n)) => json!(n),
        Some(Kind::StringValue(s)) => json!(s),
        Some(Kind::BoolValue(b)) => json!(b),
        Some(Kind::ListValue(l)) => Value::Array(l.values.iter().map(pb_to_json).collect()),
        Some(Kind::StructValue(s)) => Value::Object(
            s.fields
                .iter()
                .map(|(k, v)| (k.clone(), pb_to_json(v)))
                .collect(),
        ),
    }
}

/// Everything a client of the catalog gRPC layer (the gateway) can ask for
/// except `get_snapshot` must be free of the service tables.
#[tokio::test]
async fn form_schema_does_not_mention_export_tables() {
    use catalog::service::CatalogGrpc;
    use proto::catalog::v1::{VersionRef, catalog_service_server::CatalogService};
    use tonic::Request;

    let dir = tempfile::tempdir().unwrap();
    let path = write_mini(dir.path());
    let (_container, store) = fresh_store().await;
    let (v, _) = catalog_import::import(&store, &path, "mini", true)
        .await
        .unwrap();
    // The tables are really there (only `get_snapshot` reaches them).
    let snap = store.snapshot(Some(v)).await.unwrap();
    assert!(snap.tables.contains_key("__export_template"));

    let grpc = CatalogGrpc::new(store.clone());
    let by_version = Request::new(VersionRef { version: Some(v) });
    let schema = grpc.get_form_schema(by_version).await.unwrap().into_inner();
    let by_default = Request::new(VersionRef { version: None });
    let default_schema = grpc.get_form_schema(by_default).await.unwrap().into_inner();
    let list = grpc
        .list_versions(Request::new(()))
        .await
        .unwrap()
        .into_inner();
    let active = grpc
        .get_active_version(Request::new(()))
        .await
        .unwrap()
        .into_inner();

    let schema_json = pb_to_json(&prost_types::Value {
        kind: Some(prost_types::value::Kind::StructValue(
            schema.schema.clone().unwrap(),
        )),
    })
    .to_string();
    let dumps = [
        format!("{schema:?}"),
        format!("{default_schema:?}"),
        format!("{list:?}"),
        format!("{active:?}"),
        schema_json,
    ];
    for dump in &dumps {
        for needle in [
            "__export",
            "__binding",
            "__results",
            "__manifest",
            "__scrub",
            "xl/worksheets",
            "xl/workbook",
        ] {
            assert!(!dump.contains(needle), "{needle} in {dump}");
        }
    }
    assert_eq!(list.versions.len(), 1);
    assert_eq!(active.id, v);
}

#[tokio::test]
async fn cli_run_imports_and_prints_the_version_id() {
    let dir = tempfile::tempdir().unwrap();
    let (_container, store) = fresh_store().await;
    let cli = |file| catalog_import::cli::Cli {
        file,
        source: "via cli".to_owned(),
        activate: true,
        matrix: false,
    };

    let (line, _) = catalog_import::cli::run(&cli(write_mini(dir.path())), &store)
        .await
        .unwrap();
    let id: i64 = line.parse().unwrap();
    assert!(!store.snapshot(Some(id)).await.unwrap().tables.is_empty());

    let err = catalog_import::cli::run(&cli(dir.path().join("nope.xlsx")), &store)
        .await
        .unwrap_err();
    assert_eq!(err.to_string(), "import failed");
}

#[tokio::test]
async fn cli_connect_needs_a_url_and_opens_the_database() {
    let err = catalog_import::cli::connect(None).await.err().unwrap();
    assert_eq!(err.to_string(), "DATABASE_URL is not set");

    let (_container, url) = testkit::postgres().await;
    let store = catalog_import::cli::connect(Some(url.clone()))
        .await
        .unwrap();
    store.migrate().await.unwrap();
    store.ping().await.unwrap();

    let dir = tempfile::tempdir().unwrap();
    let cli = catalog_import::cli::Cli {
        file: write_mini(dir.path()),
        source: "via execute".to_owned(),
        activate: true,
        matrix: false,
    };
    catalog_import::cli::execute(&cli, Some(url)).await.unwrap();
    let err = catalog_import::cli::execute(&cli, None).await.unwrap_err();
    assert_eq!(err.to_string(), "DATABASE_URL is not set");
}
