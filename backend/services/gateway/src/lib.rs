//! HTTP/JSON gateway of the LCC system: the only public service.
//!
//! Speaks HTTP to the frontend and gRPC to `auth`, `catalog`, `calc` and
//! `assessments`. Access tokens are verified locally with the public key
//! published by `auth`.

pub mod app;
pub mod auth;
pub mod config;
pub mod convert;
pub mod dto;
pub mod errors;
pub mod exact;
pub mod extract;
pub mod form_cache;
pub mod request_id;
pub mod routes;
pub mod sessions;
pub mod startup;
pub mod validate;
