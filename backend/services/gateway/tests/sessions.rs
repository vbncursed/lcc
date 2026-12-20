//! Cookie handling and Redis-backed session checks.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: test code
mod support;

use std::sync::Arc;

use gateway::sessions::RedisSessions;
use redis::AsyncCommands;
use support::{Harness, SID, USER};

const CLEARED: &str =
    "refresh_token=; HttpOnly; SameSite=Strict; Path=/api/v1/auth; Max-Age=0; Secure";
const LOGIN: &str = r#"{"email":"a@b.c","password":"pw"}"#;

fn set_cookie(r: &support::Reply) -> String {
    r.headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn login_refresh_set_cookie_and_hide_refresh_token() {
    let h = Harness::new().await;
    for (path, body, cookie) in [
        ("/api/v1/auth/login", Some(LOGIN), None),
        ("/api/v1/auth/refresh", None, Some("a=b; refresh_token=old")),
    ] {
        let headers: Vec<_> = cookie.map(|c| ("cookie", c)).into_iter().collect();
        let r = h.send("POST", path, None, &headers, body).await;
        assert_eq!(r.status, 200, "{path}");
        assert!(r.body.get("refresh_token").is_none(), "{path}");
        assert_eq!(r.body["access_token"], "acc");
        assert_eq!(
            set_cookie(&r),
            "refresh_token=ref; HttpOnly; SameSite=Strict; Path=/api/v1/auth; Max-Age=604800; \
            Secure"
        );
    }
    assert_eq!(h.fakes.refresh_seen.lock().unwrap().as_deref(), Some("old"));
}

#[tokio::test]
async fn refresh_without_cookie_is_401() {
    let h = Harness::new().await;
    let r = h
        .send("POST", "/api/v1/auth/refresh", None, &[], None)
        .await;
    assert_eq!(r.status, 401);
    assert_eq!(set_cookie(&r), CLEARED);
}

#[tokio::test]
async fn rejected_refresh_cookie_is_cleared() {
    let h = Harness::new().await;
    let r = h
        .send(
            "POST",
            "/api/v1/auth/refresh",
            None,
            &[("cookie", "refresh_token=reused")],
            None,
        )
        .await;
    assert_eq!(r.status, 401);
    assert_eq!(set_cookie(&r), CLEARED);
}

#[tokio::test]
async fn logout_clears_cookie_and_is_204_even_without_session() {
    let h = Harness::new().await;
    let r = h.auth("POST", "/api/v1/auth/logout", None).await;
    assert_eq!(r.status, 204);
    assert!(set_cookie(&r).starts_with("refresh_token=;"));
    assert!(set_cookie(&r).contains("Max-Age=0"));
    assert_eq!(h.fakes.logouts.lock().unwrap().as_slice(), [SID]);
}

#[tokio::test]
async fn logout_with_expired_token_ends_session_and_clears_cookie() {
    let h = Harness::new().await;
    let t = support::token_with(&h.key, USER, support::now() - 3600);
    let r = h
        .send("POST", "/api/v1/auth/logout", Some(&t), &[], None)
        .await;
    assert_eq!(r.status, 204);
    assert!(set_cookie(&r).contains("Max-Age=0"));
    assert_eq!(h.fakes.logouts.lock().unwrap().as_slice(), [SID]);
}

#[tokio::test]
async fn logout_clears_cookie_even_when_rejected_with_401() {
    let h = Harness::new().await;
    let r = h.send("POST", "/api/v1/auth/logout", None, &[], None).await;
    assert_eq!(r.status, 401);
    assert_eq!(set_cookie(&r), CLEARED);
}

#[tokio::test]
async fn session_in_redis_is_required_and_redis_down_is_503() {
    let (c, url) = testkit::redis().await;
    let mut rd = redis::Client::open(url.clone())
        .unwrap()
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    let h = Harness::build(true, Arc::new(RedisSessions::connect(&url).await.unwrap())).await;
    let me = || h.auth("GET", "/api/v1/assessments", None);

    assert_eq!(me().await.status, 401, "no session yet");
    let _: () = rd.hset(format!("sess:{SID}"), "uid", USER).await.unwrap();
    assert_eq!(me().await.status, 200);

    // Auth (fake here) deletes the key on logout; the same token is then rejected.
    assert_eq!(
        h.auth("POST", "/api/v1/auth/logout", None).await.status,
        204
    );
    let _: () = rd.del(format!("sess:{SID}")).await.unwrap();
    assert_eq!(me().await.status, 401);
    assert_eq!(
        h.auth("POST", "/api/v1/auth/logout", None).await.status,
        204
    );

    let _: () = rd.hset(format!("sess:{SID}"), "uid", USER).await.unwrap();
    c.stop().await.unwrap();
    assert_eq!(me().await.status, 503);
}
