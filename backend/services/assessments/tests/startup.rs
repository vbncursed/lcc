//! `startup::build` against a real Postgres.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

use assessments::{config::Config, startup};

fn config(database_url: &str, calc_url: &str) -> Config {
    Config::load(&|k| match k {
        "DATABASE_URL" => Some(database_url.to_owned()),
        "CALC_URL" => Some(calc_url.to_owned()),
        "CATALOG_URL" => Some("http://catalog:50052".to_owned()),
        _ => None,
    })
    .unwrap()
}

#[tokio::test]
async fn build_applies_migrations() {
    let (_container, url) = testkit::postgres().await;

    startup::build(&config(&url, "http://calc:50053"))
        .await
        .unwrap();

    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let table: Option<String> = sqlx::query_scalar("SELECT to_regclass('assessments')::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(table.as_deref(), Some("assessments"));
}

#[tokio::test]
async fn build_rejects_an_invalid_upstream_url() {
    let (_container, url) = testkit::postgres().await;

    let err = startup::build(&config(&url, "not a uri"))
        .await
        .err()
        .unwrap();
    assert_eq!(err.to_string(), "invalid CALC_URL or CATALOG_URL");
}
