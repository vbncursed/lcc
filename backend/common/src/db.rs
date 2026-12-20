//! Postgres connection every database-backed service opens the same way.

use anyhow::Context;
use sqlx::{PgPool, postgres::PgPoolOptions};

const MAX_CONNECTIONS: u32 = 10;

/// A pool of at most ten connections to `url`.
///
/// # Errors
/// The database cannot be reached with `url`.
pub async fn connect_pool(url: &str) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .connect(url)
        .await
        .context("connecting to database")
}
