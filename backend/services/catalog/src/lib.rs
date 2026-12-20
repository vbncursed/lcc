//! Versioned reference-data catalog: storage and gRPC service.

mod legacy_format;
#[cfg(test)]
mod legacy_format_tests;
mod legacy_hint;

pub mod config;
pub mod error;
pub mod service;
pub mod startup;
pub mod store;
