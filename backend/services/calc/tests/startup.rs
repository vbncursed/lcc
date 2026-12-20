//! `startup::build` constructs the service without reaching catalog.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

use calc::{config::Config, startup};

fn config(catalog_url: &str) -> Config {
    Config::load(&|k| (k == "CATALOG_URL").then(|| catalog_url.to_owned())).unwrap()
}

#[test]
fn build_is_lazy_so_an_absent_catalog_does_not_matter() {
    // Needs a runtime: the lazy channel is created inside one.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _guard = rt.enter();
    assert!(startup::build(&config("http://127.0.0.1:1")).is_ok());
}

#[test]
fn build_rejects_an_invalid_catalog_url() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _guard = rt.enter();
    let err = startup::build(&config("not a uri")).err().unwrap();
    assert_eq!(err.to_string(), "invalid CATALOG_URL");
}
