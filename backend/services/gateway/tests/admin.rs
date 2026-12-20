//! Admin routes and closed registration, against fake upstreams.
//! (Real auth + Redis end to end is covered by the manual stack check.)
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: test code
mod support;

use serde_json::json;
use support::{Harness, OTHER, USER};
use tonic::Status;

const PW: &str = "S3cret-pass-1";

fn body(v: &serde_json::Value) -> String {
    v.to_string()
}

async fn admin(
    h: &Harness,
    method: &str,
    path: &str,
    b: Option<&serde_json::Value>,
) -> support::Reply {
    let t = h.token_for(USER, "admin");
    h.send(method, path, Some(&t), &[], b.map(body).as_deref())
        .await
}

fn routes() -> Vec<(&'static str, String, Option<serde_json::Value>)> {
    vec![
        ("GET", "/api/v1/admin/users".into(), None),
        (
            "POST",
            "/api/v1/admin/users".into(),
            Some(json!({"email": "n@x.y", "role": "user", "password": PW})),
        ),
        (
            "POST",
            format!("/api/v1/admin/users/{OTHER}/reset-password"),
            Some(json!({"new_password": PW})),
        ),
        (
            "POST",
            format!("/api/v1/admin/users/{OTHER}/active"),
            Some(json!({"active": true})),
        ),
    ]
}

#[tokio::test]
async fn register_route_is_gone() {
    let h = Harness::new().await;
    let r = h
        .send(
            "POST",
            "/api/v1/auth/register",
            None,
            &[],
            Some(r#"{"email":"a@b.c","password":"password1"}"#),
        )
        .await;
    assert_eq!(r.status, 404);
}

#[tokio::test]
async fn every_admin_route_needs_token_then_admin_role() {
    let h = Harness::new().await;
    for (i, (m, p, b)) in routes().into_iter().enumerate() {
        let bs = b.as_ref().map(body);
        assert_eq!(
            h.send(m, &p, None, &[], bs.as_deref()).await.status,
            401,
            "{p}"
        );
        // Pre-role token (no claim) counts as `user`.
        let old = h.token();
        assert_eq!(
            h.send(m, &p, Some(&old), &[], bs.as_deref()).await.status,
            403,
            "{p}"
        );
        let user = h.token_for(USER, "user");
        let r = h.send(m, &p, Some(&user), &[], bs.as_deref()).await;
        assert_eq!(
            (r.status, r.body["code"].as_str()),
            (403, Some("forbidden")),
            "{p}"
        );
        // Only the admin request of each earlier route reached auth.
        assert_eq!(h.fakes.admin_calls.lock().unwrap().len(), i, "{p}");
        let ok = admin(&h, m, &p, b.as_ref()).await;
        assert!(ok.status < 300, "{p}: {}", ok.status);
    }
    assert_eq!(
        *h.fakes.admin_calls.lock().unwrap(),
        ["list_users", "create_user", "reset_password", "set_active"]
    );
}

#[tokio::test]
async fn create_user_returns_dto_without_password_and_maps_errors() {
    let h = Harness::new().await;
    let ok = admin(
        &h,
        "POST",
        "/api/v1/admin/users",
        Some(&json!({"email": "n@x.y", "role": "user", "password": PW})),
    )
    .await;
    assert_eq!(ok.status, 201);
    assert_eq!(ok.body["email"], "n@x.y");
    assert_eq!(ok.body["active"], true);
    assert!(ok.body["created_at"].as_str().unwrap().ends_with('Z'));
    assert!(!String::from_utf8_lossy(&ok.raw).contains(PW));

    let dup = admin(
        &h,
        "POST",
        "/api/v1/admin/users",
        Some(&json!({"email": "dup@x.y", "role": "user", "password": PW})),
    )
    .await;
    assert_eq!(dup.status, 409);
    let weak = admin(
        &h,
        "POST",
        "/api/v1/admin/users",
        Some(&json!({"email": "w@x.y", "role": "user", "password": "short"})),
    )
    .await;
    assert_eq!(weak.status, 400);
    assert!(!String::from_utf8_lossy(&weak.raw).contains("short\""));
}

#[tokio::test]
async fn list_filters_by_query_and_role() {
    let h = Harness::new().await;
    let emails = |r: &support::Reply| -> Vec<String> {
        r.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["email"].as_str().unwrap().to_owned())
            .collect()
    };
    let all = admin(&h, "GET", "/api/v1/admin/users", None).await;
    assert_eq!(emails(&all).len(), 2);
    let q = admin(&h, "GET", "/api/v1/admin/users?query=alic", None).await;
    assert_eq!(emails(&q), ["alice@x.y"]);
    let r = admin(&h, "GET", "/api/v1/admin/users?role=admin", None).await;
    assert_eq!(emails(&r), ["boss@x.y"]);
    let both = admin(&h, "GET", "/api/v1/admin/users?query=x.y&role=user", None).await;
    assert_eq!(emails(&both), ["alice@x.y"]);
    let bad = admin(&h, "GET", "/api/v1/admin/users?role=root", None).await;
    assert_eq!(bad.status, 400);
}

#[tokio::test]
async fn admin_cannot_disable_themselves_without_calling_auth() {
    let h = Harness::new().await;
    let r = admin(
        &h,
        "POST",
        &format!("/api/v1/admin/users/{USER}/active"),
        Some(&json!({"active": false})),
    )
    .await;
    assert_eq!((r.status, r.body["code"].as_str()), (409, Some("conflict")));
    assert!(h.fakes.admin_calls.lock().unwrap().is_empty());
    // Enabling oneself is harmless and goes through.
    let r = admin(
        &h,
        "POST",
        &format!("/api/v1/admin/users/{USER}/active"),
        Some(&json!({"active": true})),
    )
    .await;
    assert_eq!(r.status, 200);
}

#[tokio::test]
async fn upstream_errors_map_to_http() {
    let h = Harness::new().await;
    let set = |code: Status| *h.fakes.admin_error.lock().unwrap() = Some(code);
    let active = format!("/api/v1/admin/users/{OTHER}/active");
    let off = json!({"active": false});
    for (st, want) in [
        (Status::failed_precondition("last admin"), 409),
        (Status::not_found("user not found"), 404),
        (Status::invalid_argument("bad"), 400),
        (Status::unavailable("redis"), 503),
    ] {
        set(st);
        let r = admin(&h, "POST", &active, Some(&off)).await;
        assert_eq!(r.status, want);
    }
    set(Status::unavailable("redis"));
    let r = admin(
        &h,
        "POST",
        &format!("/api/v1/admin/users/{OTHER}/reset-password"),
        Some(&json!({"new_password": PW})),
    )
    .await;
    assert_eq!(r.status, 503);
    assert!(
        r.body["message"]
            .as_str()
            .unwrap()
            .contains("safe to repeat")
    );
    let bad = admin(&h, "POST", "/api/v1/admin/users/nope/active", Some(&off)).await;
    assert_eq!(bad.status, 400);
    let weak = {
        *h.fakes.admin_error.lock().unwrap() = None;
        admin(
            &h,
            "POST",
            &format!("/api/v1/admin/users/{OTHER}/reset-password"),
            Some(&json!({"new_password": "short"})),
        )
        .await
    };
    assert_eq!(weak.status, 400);
}
