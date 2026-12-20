//! `startup::build` against a real Postgres.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

use catalog::{config::Config, startup};

fn config(database_url: &str) -> Config {
    Config::load(&|k| (k == "DATABASE_URL").then(|| database_url.to_owned())).unwrap()
}

#[tokio::test]
async fn build_applies_migrations() {
    let (_container, url) = testkit::postgres().await;

    startup::build(&config(&url)).await.unwrap();

    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let table: Option<String> = sqlx::query_scalar("SELECT to_regclass('pat_matrix')::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(table.as_deref(), Some("pat_matrix"));
}
