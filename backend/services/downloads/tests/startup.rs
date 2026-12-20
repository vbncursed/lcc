//! `startup::build` against a real Postgres.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

use downloads::{config::Config, startup};
#[tokio::test]
async fn build_applies_migrations() {
    let (_container, url) = testkit::postgres().await;
    let cfg = Config::load(&|k| (k == "DATABASE_URL").then(|| url.clone())).unwrap();

    startup::build(&cfg).await.unwrap();

    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    for table in ["downloads", "download_files"] {
        let found: Option<String> = sqlx::query_scalar("SELECT to_regclass($1)::text")
            .bind(table)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(found.as_deref(), Some(table));
    }
}
