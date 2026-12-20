//! Which catalog version a caller may pick on `/calc` and `/export`, and the
//! per-version cache of parsed form rules.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: test code
mod support;

use support::{Harness, USER};

const CALC: &str = "/api/v1/calc";

fn body(version: i64) -> String {
    format!(r#"{{"params":{{}},"catalog_version":{version}}}"#)
}

#[tokio::test]
async fn user_cannot_pick_a_non_active_version() {
    let h = Harness::new().await;
    for path in [CALC, "/api/v1/export"] {
        let r = h.auth("POST", path, Some(&body(1))).await;
        assert_eq!(r.status, 404, "{path}");
        assert_eq!(r.body["code"], "not_found");
    }
    assert!(h.fakes.calc.lock().unwrap().is_none());
    assert!(h.fakes.export.lock().unwrap().is_none());
}

#[tokio::test]
async fn user_may_name_the_active_version_and_admin_any_retained_one() {
    let h = Harness::new().await;
    assert_eq!(h.auth("POST", CALC, Some(&body(2))).await.status, 200);
    let t = h.token_for(USER, "admin");
    let r = h.send("POST", CALC, Some(&t), &[], Some(&body(1))).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let seen = h.fakes.calc.lock().unwrap().clone().unwrap();
    assert_eq!(seen.msg.catalog_version, Some(1));
}

#[tokio::test]
async fn form_rules_are_fetched_once_per_version_and_follow_the_active_one() {
    let h = Harness::new().await;
    let post = || h.auth("POST", CALC, Some(r#"{"params":{}}"#));
    assert_eq!(post().await.status, 200);
    assert_eq!(post().await.status, 200);
    assert_eq!(
        h.fakes.schema_versions.lock().unwrap().as_slice(),
        [Some(2)]
    );

    *h.fakes.active_version.lock().unwrap() = Some(3);
    assert_eq!(post().await.status, 200);
    assert_eq!(post().await.status, 200);
    assert_eq!(
        h.fakes.schema_versions.lock().unwrap().as_slice(),
        [Some(2), Some(3)]
    );
}

#[tokio::test]
async fn the_rules_cache_is_bounded() {
    let h = Harness::new().await;
    let t = h.token_for(USER, "admin");
    for v in 10..30 {
        let r = h.send("POST", CALC, Some(&t), &[], Some(&body(v))).await;
        assert_eq!(r.status, 200);
    }
    // Version 10 was evicted long ago: asking again fetches it again.
    let n = h.fakes.schema_versions.lock().unwrap().len();
    h.send("POST", CALC, Some(&t), &[], Some(&body(10))).await;
    assert_eq!(h.fakes.schema_versions.lock().unwrap().len(), n + 1);
}
