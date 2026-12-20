//! Shared building blocks for LCC backend services.

#![cfg_attr(test, allow(clippy::unwrap_used))]

/// Re-exported for [`service_main!`].
pub use anyhow;

pub mod boot;
pub mod config;
pub mod db;
pub mod grpc;
pub mod health;
pub mod meta;
pub mod paging;
pub mod sessions;
pub mod shutdown;
pub mod sql;
pub mod telemetry;
