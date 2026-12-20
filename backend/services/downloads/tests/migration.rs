//! The journal stores the catalog version as a number, like calc does.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

mod support;

use support::{ALICE, env, page, request};

#[tokio::test]
async fn catalog_version_column_is_bigint() {
    let env = env().await;
    let ty: String = sqlx::query_scalar(
        "SELECT data_type FROM information_schema.columns \
         WHERE table_name = 'downloads' AND column_name = 'catalog_version'",
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert_eq!(ty, "bigint");
}

#[tokio::test]
async fn catalog_version_round_trips_as_a_number() {
    let mut env = env().await;
    let mut req = request(ALICE, "a@b.c", b"x".to_vec());
    req.catalog_version = 5_000_000_000; // does not fit i32
    env.client.record(req).await.unwrap();

    let list = env
        .client
        .list(page("", "", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(list.items[0].catalog_version, 5_000_000_000);
}
