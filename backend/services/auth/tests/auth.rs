#![allow(clippy::unwrap_used)]

use std::process::Command;

use auth::{
    hash_gate::HashGate,
    service::AuthGrpc,
    sessions::Sessions,
    store::Store,
    tokens::{self, TokenSigner},
};
use ed25519_dalek::{
    SigningKey,
    pkcs8::{EncodePrivateKey, spki::der::pem::LineEnding},
};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use proto::auth::v1::{
    CreateUserRequest, Credentials, ListUsersRequest, LogoutRequest, RefreshRequest,
    ResetPasswordRequest, SetActiveRequest, TokenPair, User, auth_service_server::AuthService,
};
use sqlx::postgres::PgPoolOptions;
use testcontainers::ContainerAsync;
use testcontainers_modules::{postgres::Postgres, redis::Redis};
use tonic::{Code, Request};

struct Env {
    // Keeps the container alive for the duration of the test.
    _container: ContainerAsync<Postgres>,
    redis_container: ContainerAsync<Redis>,
    pool: sqlx::PgPool,
    rd: redis::aio::ConnectionManager,
    grpc: AuthGrpc,
}

/// Throwaway Ed25519 key generated at test time from fixed bytes.
fn test_key_pem(seed: u8) -> String {
    SigningKey::from_bytes(&[seed; 32])
        .to_pkcs8_pem(LineEnding::LF)
        .unwrap()
        .to_string()
}

async fn env() -> Env {
    env_with_gate(None).await
}

async fn env_with_gate(gate: Option<HashGate>) -> Env {
    let (container, url) = testkit::postgres().await;
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    let store = Store::new(pool.clone());
    store.migrate().await.unwrap();
    let signer = TokenSigner::from_pem(&test_key_pem(7)).unwrap();
    let (redis_container, rurl) = testkit::redis().await;
    let sessions = Sessions::connect(&rurl, tokens::REFRESH_TTL_SECS)
        .await
        .unwrap();
    let rd = redis::aio::ConnectionManager::new(redis::Client::open(rurl).unwrap())
        .await
        .unwrap();
    Env {
        _container: container,
        redis_container,
        pool,
        rd,
        grpc: match gate {
            Some(g) => AuthGrpc::with_gate(store, sessions, signer, g).unwrap(),
            None => AuthGrpc::new(store, sessions, signer).unwrap(),
        },
    }
}

async fn keys(e: &Env, pattern: &str) -> Vec<String> {
    redis::cmd("KEYS")
        .arg(pattern)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap()
}

async fn ttl(e: &Env, key: &str) -> i64 {
    redis::cmd("TTL")
        .arg(key)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap()
}

fn refresh_req(token: &str) -> Request<RefreshRequest> {
    Request::new(RefreshRequest {
        refresh_token: token.to_owned(),
    })
}

/// Verifies an access token the way the gateway does.
fn verify_access(
    token: &str,
    public_pem: &str,
) -> Result<tokens::Claims, jsonwebtoken::errors::Error> {
    let key = jsonwebtoken::DecodingKey::from_ed_pem(public_pem.as_bytes())?;
    let mut validation = jsonwebtoken::Validation::new(Algorithm::EdDSA);
    validation.leeway = 0;
    validation.set_required_spec_claims(&["exp", "sub"]);
    Ok(jsonwebtoken::decode::<tokens::Claims>(token, &key, &validation)?.claims)
}

fn sid_of(pair: &TokenPair, pem: &str) -> String {
    verify_access(&pair.access_token, pem).unwrap().sid
}

fn creds(email: &str, password: &str) -> Request<Credentials> {
    Request::new(Credentials {
        email: email.to_owned(),
        password: password.to_owned(),
    })
}

async fn public_pem(e: &Env) -> String {
    e.grpc
        .get_public_key(Request::new(()))
        .await
        .unwrap()
        .into_inner()
        .pem
}

/// Creates a plain user (admin path) and logs them in.
async fn register(e: &Env, email: &str, password: &str) -> TokenPair {
    create(e, email, password, "user").await.unwrap();
    e.grpc
        .login(creds(email, password))
        .await
        .unwrap()
        .into_inner()
}

#[tokio::test]
async fn create_then_login_returns_tokens() {
    let e = env().await;
    let reg = register(&e, "  User@Example.com ", "correct horse").await;
    let login = e
        .grpc
        .login(creds("user@example.com", "correct horse"))
        .await
        .unwrap()
        .into_inner();
    let pem = public_pem(&e).await;
    let a = verify_access(&reg.access_token, &pem).unwrap();
    let b = verify_access(&login.access_token, &pem).unwrap();
    assert_eq!(a.sub, b.sub);
    assert!(uuid::Uuid::parse_str(&a.sub).is_ok());
    assert_eq!(login.refresh_token.len(), 43);
    assert_ne!(reg.refresh_token, login.refresh_token);
    let pk = e
        .grpc
        .get_public_key(Request::new(()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(pk.algorithm, "EdDSA");
    assert!(pk.pem.starts_with("-----BEGIN PUBLIC KEY-----"));
}

#[tokio::test]
async fn duplicate_email_is_already_exists() {
    let e = env().await;
    register(&e, "a@b.com", "password1").await;
    let err = create(&e, "A@B.COM", "password2", "user")
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::AlreadyExists);
}

#[tokio::test]
async fn wrong_password_is_unauthenticated() {
    let e = env().await;
    register(&e, "a@b.com", "password1").await;
    let wrong = e
        .grpc
        .login(creds("a@b.com", "password2"))
        .await
        .unwrap_err();
    let unknown = e
        .grpc
        .login(creds("nobody@b.com", "password2"))
        .await
        .unwrap_err();
    assert_eq!(wrong.code(), Code::Unauthenticated);
    assert_eq!(unknown.code(), Code::Unauthenticated);
    assert_eq!(wrong.message(), unknown.message());
}

#[tokio::test]
async fn refresh_rotates_and_old_token_stops_working() {
    let e = env().await;
    let first = register(&e, "a@b.com", "password1").await;
    let second = e
        .grpc
        .refresh(Request::new(RefreshRequest {
            refresh_token: first.refresh_token.clone(),
        }))
        .await
        .unwrap()
        .into_inner();
    assert_ne!(second.refresh_token, first.refresh_token);
    let replay = e
        .grpc
        .refresh(Request::new(RefreshRequest {
            refresh_token: first.refresh_token.clone(),
        }))
        .await
        .unwrap_err();
    assert_eq!(replay.code(), Code::Unauthenticated);
    // The new token works; only the latest refresh key is live, stored hashed.
    e.grpc
        .refresh(refresh_req(&second.refresh_token))
        .await
        .unwrap();
    let live = keys(&e, "refresh:*").await;
    assert_eq!(live.len(), 1);
    assert!(!live[0].contains(&first.refresh_token) && !live[0].contains(&second.refresh_token));
}

#[tokio::test]
async fn expired_and_unknown_refresh_tokens_are_unauthenticated() {
    let e = env().await;
    let pair = register(&e, "a@b.com", "password1").await;
    let _: i64 = redis::cmd("DEL")
        .arg(keys(&e, "refresh:*").await)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    for token in [pair.refresh_token, "bogus".to_owned()] {
        let err = e.grpc.refresh(refresh_req(&token)).await.unwrap_err();
        assert_eq!(err.code(), Code::Unauthenticated);
    }
}

#[tokio::test]
async fn login_creates_session_keys_with_seven_day_ttl() {
    let e = env().await;
    register(&e, "a@b.com", "password1").await;
    let pair = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap()
        .into_inner();
    let sid = sid_of(&pair, &public_pem(&e).await);
    let sess = format!("sess:{sid}");
    assert_eq!(keys(&e, &sess).await.len(), 1);
    assert_eq!(keys(&e, "refresh:*").await.len(), 2);
    let usess = keys(&e, "usess:*").await;
    assert_eq!(usess.len(), 1);
    for k in [sess, usess[0].clone()] {
        assert!((604_700..=604_800).contains(&ttl(&e, &k).await), "{k}");
    }
    for k in keys(&e, "refresh:*").await {
        assert!((604_700..=604_800).contains(&ttl(&e, &k).await), "{k}");
    }
    let members: Vec<String> = redis::cmd("ZRANGE")
        .arg(&usess[0])
        .arg(0)
        .arg(-1)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    assert_eq!(members.len(), 2);
}

#[tokio::test]
async fn replay_within_grace_is_401_keeps_session_and_new_token() {
    let e = env().await;
    let first = register(&e, "a@b.com", "password1").await;
    let pem = public_pem(&e).await;
    let second = e
        .grpc
        .refresh(refresh_req(&first.refresh_token))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(sid_of(&first, &pem), sid_of(&second, &pem));
    let err = e
        .grpc
        .refresh(refresh_req(&first.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
    // A benign double submit (two tabs) must not log the user out.
    assert_eq!(keys(&e, "sess:*").await.len(), 1);
    e.grpc
        .refresh(refresh_req(&second.refresh_token))
        .await
        .unwrap();
}

#[tokio::test]
async fn create_prunes_dead_sids_from_usess() {
    let e = env().await;
    let pem = public_pem(&e).await;
    let first = register(&e, "a@b.com", "password1").await;
    let dead = sid_of(&first, &pem);
    let _: i64 = redis::cmd("DEL")
        .arg(common::sessions::sess_key(&dead))
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    let second = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap()
        .into_inner();
    let usess = keys(&e, "usess:*").await;
    let members: Vec<String> = redis::cmd("ZRANGE")
        .arg(&usess[0])
        .arg(0)
        .arg(-1)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    assert_eq!(members, [sid_of(&second, &pem)]);
}

#[tokio::test]
async fn logout_kills_session_and_refresh_and_is_idempotent() {
    let e = env().await;
    let pair = register(&e, "a@b.com", "password1").await;
    let sid = sid_of(&pair, &public_pem(&e).await);
    for _ in 0..2 {
        e.grpc
            .logout(Request::new(LogoutRequest {
                session_id: sid.clone(),
            }))
            .await
            .unwrap();
    }
    let exists: bool = redis::cmd("EXISTS")
        .arg(common::sessions::sess_key(&sid))
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    assert!(!exists);
    assert_eq!(keys(&e, "refresh:*").await.len(), 0);
    let err = e
        .grpc
        .refresh(refresh_req(&pair.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
}

#[tokio::test]
async fn redis_down_login_and_refresh_are_unavailable() {
    let e = env().await;
    let pair = register(&e, "a@b.com", "password1").await;
    // why: paused, not stopped: a stopped container frees its port, and the reconnect could reach
    // another parallel test's Redis (which answers "unknown token", a 401, instead of 503).
    e.redis_container.pause().await.unwrap();
    let err = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unavailable, "{err:?}");
    let err = e
        .grpc
        .refresh(refresh_req(&pair.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unavailable, "{err:?}");
}

#[tokio::test]
async fn invalid_input_is_invalid_argument_naming_the_field() {
    let e = env().await;
    for email in ["", "no-at", "@b.com", "a@", "a@b@c"] {
        let err = create(&e, email, "password1", "user").await.unwrap_err();
        assert_eq!(err.code(), Code::InvalidArgument, "{email}");
        assert!(err.message().contains("email"));
    }
    let err = create(&e, "a@b.com", "short", "user").await.unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
    assert!(err.message().contains("password"));
}

#[tokio::test]
async fn access_token_verifies_with_public_key_and_expires() {
    let e = env().await;
    let pair = register(&e, "a@b.com", "password1").await;
    let pem = public_pem(&e).await;
    let claims = verify_access(&pair.access_token, &pem).unwrap();
    assert_eq!(claims.exp - claims.iat, 24 * 3600);
    assert_eq!(pair.access_expires_at.unwrap().seconds, claims.exp);

    // Expired token signed with the same key is rejected.
    let past = chrono::Utc::now().timestamp() - 3600;
    let expired = jsonwebtoken::encode(
        &Header::new(Algorithm::EdDSA),
        &tokens::Claims {
            sub: claims.sub.clone(),
            exp: past + 900,
            iat: past,
            role: "user".into(),
            sid: "s".into(),
            email: String::new(),
        },
        &EncodingKey::from_ed_pem(test_key_pem(7).as_bytes()).unwrap(),
    )
    .unwrap();
    assert!(verify_access(&expired, &pem).is_err());

    // Tampered signature is rejected.
    let mut tampered = pair.access_token.clone();
    let last = tampered.pop().unwrap();
    tampered.push(if last == 'A' { 'B' } else { 'A' });
    assert!(verify_access(&tampered, &pem).is_err());

    // Token signed by a different key is rejected.
    let other = TokenSigner::from_pem(&test_key_pem(9)).unwrap();
    let (foreign, _) = other
        .issue_access(&auth::tokens::Subject {
            user_id: uuid::Uuid::new_v4(),
            role: "user",
            sid: "s",
            email: "a@b.c",
        })
        .unwrap();
    assert!(verify_access(&foreign, &pem).is_err());
}

#[test]
fn signer_rejects_missing_or_invalid_key() {
    assert!(TokenSigner::from_pem("").is_err());
    assert!(TokenSigner::from_pem("not a pem").is_err());
}

#[test]
fn startup_fails_without_signing_key() {
    let out = Command::new(env!("CARGO_BIN_EXE_auth"))
        .env_remove("AUTH_SIGNING_KEY_PEM")
        .env("DATABASE_URL", "postgres://invalid")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("AUTH_SIGNING_KEY_PEM"));

    let out = Command::new(env!("CARGO_BIN_EXE_auth"))
        .env("AUTH_SIGNING_KEY_PEM", "garbage")
        .env("DATABASE_URL", "postgres://invalid")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("AUTH_SIGNING_KEY_PEM"));
    assert!(!stderr.contains("garbage"));
}

#[tokio::test]
async fn password_over_limit_is_invalid_argument() {
    let e = env().await;
    let err = create(&e, "a@b.com", &"p".repeat(1025), "user")
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
    assert!(err.message().contains("password"));
    let err = e
        .grpc
        .login(creds("a@b.com", &"p".repeat(1025)))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
    // The limit itself is accepted.
    register(&e, "a@b.com", &"p".repeat(1024)).await;
}

#[tokio::test]
async fn email_over_limit_is_invalid_argument() {
    let e = env().await;
    let long = format!("{}@b.com", "a".repeat(250));
    for result in [
        create(&e, &long, "password1", "user").await.map(|_| ()),
        e.grpc.login(creds(&long, "password1")).await.map(|_| ()),
    ] {
        let err = result.unwrap_err();
        assert_eq!(err.code(), Code::InvalidArgument);
        assert!(err.message().contains("email"));
    }
}

#[tokio::test]
async fn access_token_carries_role_and_rows_default_to_user() {
    let e = env().await;
    let pair = register(&e, "a@b.com", "password1").await;
    let pem = public_pem(&e).await;
    assert_eq!(
        verify_access(&pair.access_token, &pem).unwrap().role,
        "user"
    );
    // A row inserted the way a pre-migration user looks gets the defaults.
    sqlx::query("INSERT INTO users (id, email, password_hash) VALUES ($1, 'old@b.com', 'x')")
        .bind(uuid::Uuid::new_v4())
        .execute(&e.pool)
        .await
        .unwrap();
    let (role, active): (String, bool) =
        sqlx::query_as("SELECT role, active FROM users WHERE email = 'old@b.com'")
            .fetch_one(&e.pool)
            .await
            .unwrap();
    assert_eq!((role.as_str(), active), ("user", true));
}

#[tokio::test]
async fn inactive_user_cannot_login_and_error_matches_wrong_password() {
    let e = env().await;
    register(&e, "a@b.com", "password1").await;
    sqlx::query("UPDATE users SET active = false WHERE email = 'a@b.com'")
        .execute(&e.pool)
        .await
        .unwrap();
    let inactive = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap_err();
    let wrong = e
        .grpc
        .login(creds("a@b.com", "password2"))
        .await
        .unwrap_err();
    assert_eq!(inactive.code(), Code::Unauthenticated);
    assert_eq!(inactive.message(), wrong.message());
}

#[tokio::test]
async fn refresh_after_deactivation_is_unauthenticated_and_revokes_tokens() {
    let e = env().await;
    let pair = register(&e, "a@b.com", "password1").await;
    let other = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap()
        .into_inner();
    sqlx::query("UPDATE users SET active = false WHERE email = 'a@b.com'")
        .execute(&e.pool)
        .await
        .unwrap();
    let err = e
        .grpc
        .refresh(Request::new(RefreshRequest {
            refresh_token: pair.refresh_token,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
    assert_eq!(keys(&e, "sess:*").await.len(), 0);
    let err = e
        .grpc
        .refresh(Request::new(RefreshRequest {
            refresh_token: other.refresh_token,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
}

#[tokio::test]
async fn role_change_shows_after_refresh() {
    let e = env().await;
    let pair = register(&e, "a@b.com", "password1").await;
    sqlx::query("UPDATE users SET role = 'admin' WHERE email = 'a@b.com'")
        .execute(&e.pool)
        .await
        .unwrap();
    let new = e
        .grpc
        .refresh(Request::new(RefreshRequest {
            refresh_token: pair.refresh_token,
        }))
        .await
        .unwrap()
        .into_inner();
    let pem = public_pem(&e).await;
    assert_eq!(
        verify_access(&new.access_token, &pem).unwrap().role,
        "admin"
    );
}

async fn create(e: &Env, email: &str, password: &str, role: &str) -> Result<User, tonic::Status> {
    e.grpc
        .create_user(Request::new(CreateUserRequest {
            email: email.to_owned(),
            password: password.to_owned(),
            role: role.to_owned(),
        }))
        .await
        .map(tonic::Response::into_inner)
}

async fn set_active(e: &Env, id: &str, active: bool) -> Result<User, tonic::Status> {
    e.grpc
        .set_active(Request::new(SetActiveRequest {
            user_id: id.to_owned(),
            active,
        }))
        .await
        .map(tonic::Response::into_inner)
}

async fn list(e: &Env, query: &str, role: &str) -> Vec<String> {
    e.grpc
        .list_users(Request::new(ListUsersRequest {
            query: query.to_owned(),
            role: role.to_owned(),
            limit: 10,
            offset: 0,
        }))
        .await
        .unwrap()
        .into_inner()
        .users
        .into_iter()
        .map(|u| u.email)
        .collect()
}

async fn page(
    e: &Env,
    query: &str,
    limit: i32,
    offset: i32,
) -> Result<proto::auth::v1::ListUsersResponse, tonic::Status> {
    e.grpc
        .list_users(Request::new(ListUsersRequest {
            query: query.to_owned(),
            role: String::new(),
            limit,
            offset,
        }))
        .await
        .map(tonic::Response::into_inner)
}

async fn seed_users(e: &Env, n: i32) {
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, role, created_at) \
         SELECT gen_random_uuid(), 'u' || lpad(g::text, 2, '0') || '@x.com', 'h', 'user', \
         now() + g * interval '1 second' FROM generate_series(1, $1) g",
    )
    .bind(n)
    .execute(&e.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn create_user_makes_account_that_can_log_in() {
    let e = env().await;
    let u = create(&e, "Boss@b.com", "password1", "admin")
        .await
        .unwrap();
    assert_eq!((u.role.as_str(), u.active), ("admin", true));
    assert!(u.created_at.is_some());
    let pair = e
        .grpc
        .login(creds("boss@b.com", "password1"))
        .await
        .unwrap()
        .into_inner();
    let pem = public_pem(&e).await;
    assert_eq!(
        verify_access(&pair.access_token, &pem).unwrap().role,
        "admin"
    );
}

#[tokio::test]
async fn create_user_rejects_duplicate_weak_password_and_bad_role() {
    let e = env().await;
    create(&e, "a@b.com", "password1", "user").await.unwrap();
    let dup = create(&e, "A@B.com", "password1", "user")
        .await
        .unwrap_err();
    assert_eq!(dup.code(), Code::AlreadyExists);
    let weak = create(&e, "c@b.com", "short", "user").await.unwrap_err();
    assert_eq!(weak.code(), Code::InvalidArgument);
    let role = create(&e, "c@b.com", "password1", "root")
        .await
        .unwrap_err();
    assert_eq!(role.code(), Code::InvalidArgument);
}

#[tokio::test]
async fn list_users_filters_by_query_and_role_and_escapes_wildcards() {
    let e = env().await;
    create(&e, "alice@x.com", "password1", "user")
        .await
        .unwrap();
    create(&e, "bob_1@x.com", "password1", "admin")
        .await
        .unwrap();
    create(&e, "bobX1@x.com", "password1", "user")
        .await
        .unwrap();
    assert_eq!(list(&e, "", "").await.len(), 3);
    assert_eq!(list(&e, "ALICE", "").await, ["alice@x.com"]);
    assert_eq!(list(&e, "", "admin").await, ["bob_1@x.com"]);
    // `_` is literal, not "any char"; `%` matches nothing here.
    assert_eq!(list(&e, "bob_1", "").await, ["bob_1@x.com"]);
    assert_eq!(list(&e, "%%%", "").await.len(), 0);
    assert_eq!(list(&e, "bob", "user").await, ["bobX1@x.com"]);
}

#[tokio::test]
async fn reset_password_changes_login_and_kills_sessions() {
    let e = env().await;
    let u = create(&e, "a@b.com", "password1", "user").await.unwrap();
    create(&e, "o@b.com", "password1", "user").await.unwrap();
    let pair = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap()
        .into_inner();
    e.grpc.login(creds("o@b.com", "password1")).await.unwrap();
    let short = e
        .grpc
        .reset_password(Request::new(ResetPasswordRequest {
            user_id: u.id.clone(),
            new_password: "short".into(),
        }))
        .await
        .unwrap_err();
    assert_eq!(short.code(), Code::InvalidArgument);
    e.grpc
        .reset_password(Request::new(ResetPasswordRequest {
            user_id: u.id,
            new_password: "password2".into(),
        }))
        .await
        .unwrap();
    assert_eq!(
        e.grpc
            .login(creds("a@b.com", "password1"))
            .await
            .unwrap_err()
            .code(),
        Code::Unauthenticated
    );
    e.grpc.login(creds("a@b.com", "password2")).await.unwrap();
    let err = e
        .grpc
        .refresh(refresh_req(&pair.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
    // The other user's session survives (a@b.com has only the fresh login left).
    assert_eq!(keys(&e, "sess:*").await.len(), 2);
}

#[tokio::test]
async fn set_active_disables_and_enables_and_kills_sessions() {
    let e = env().await;
    let u = create(&e, "a@b.com", "password1", "user").await.unwrap();
    let pair = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap()
        .into_inner();
    assert!(!set_active(&e, &u.id, false).await.unwrap().active);
    assert_eq!(keys(&e, "sess:*").await.len(), 0);
    assert_eq!(
        e.grpc
            .refresh(refresh_req(&pair.refresh_token))
            .await
            .unwrap_err()
            .code(),
        Code::Unauthenticated
    );
    assert_eq!(
        e.grpc
            .login(creds("a@b.com", "password1"))
            .await
            .unwrap_err()
            .code(),
        Code::Unauthenticated
    );
    assert!(set_active(&e, &u.id, true).await.unwrap().active);
    e.grpc.login(creds("a@b.com", "password1")).await.unwrap();
    let missing = set_active(&e, &uuid::Uuid::new_v4().to_string(), false)
        .await
        .unwrap_err();
    assert_eq!(missing.code(), Code::NotFound);
}

#[tokio::test]
async fn last_active_admin_cannot_be_disabled() {
    let e = env().await;
    let a1 = create(&e, "a1@b.com", "password1", "admin").await.unwrap();
    let a2 = create(&e, "a2@b.com", "password1", "admin").await.unwrap();
    assert!(!set_active(&e, &a1.id, false).await.unwrap().active);
    let err = set_active(&e, &a2.id, false).await.unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
    assert_eq!(list(&e, "a2@b", "admin").await.len(), 1);
    // A disabled admin does not count: re-enabling a1 allows disabling a2.
    set_active(&e, &a1.id, true).await.unwrap();
    assert!(!set_active(&e, &a2.id, false).await.unwrap().active);
}

#[tokio::test]
async fn bootstrap_creates_admin_once_and_never_promotes_or_overwrites() {
    let e = env().await;
    e.grpc
        .bootstrap_admin("root@b.com", "password1".into())
        .await
        .unwrap();
    assert_eq!(list(&e, "", "admin").await, ["root@b.com"]);
    // Second run, even with other values: an admin exists, nothing changes.
    e.grpc
        .bootstrap_admin("other@b.com", "password2".into())
        .await
        .unwrap();
    e.grpc
        .bootstrap_admin("root@b.com", "password3".into())
        .await
        .unwrap();
    assert_eq!(list(&e, "", "").await, ["root@b.com"]);
    e.grpc
        .login(creds("root@b.com", "password1"))
        .await
        .unwrap();

    // No admin, but the email is an ordinary user: skipped, not promoted.
    let e = env().await;
    create(&e, "u@b.com", "password1", "user").await.unwrap();
    e.grpc
        .bootstrap_admin("u@b.com", "password9".into())
        .await
        .unwrap();
    assert_eq!(list(&e, "", "admin").await.len(), 0);
    e.grpc.login(creds("u@b.com", "password1")).await.unwrap();

    // Weak password is rejected.
    let err = e
        .grpc
        .bootstrap_admin("n@b.com", "short".into())
        .await
        .unwrap_err();
    assert!(matches!(err, auth::error::AuthError::InvalidArgument(_)));
}

#[tokio::test]
async fn list_users_pages_by_ten_and_reports_total() {
    let e = env().await;
    seed_users(&e, 12).await;
    let first = page(&e, "", 10, 0).await.unwrap();
    assert_eq!((first.users.len(), first.total), (10, 12));
    let second = page(&e, "", 10, 10).await.unwrap();
    assert_eq!((second.users.len(), second.total), (2, 12));
    assert_eq!(second.users[0].email, "u11@x.com");
}

#[tokio::test]
async fn list_users_offset_past_total_is_empty_with_total() {
    let e = env().await;
    seed_users(&e, 3).await;
    let r = page(&e, "", 10, 50).await.unwrap();
    assert_eq!((r.users.len(), r.total), (0, 3));
}

#[tokio::test]
async fn list_users_search_spans_all_pages() {
    let e = env().await;
    seed_users(&e, 25).await;
    create(&e, "needle@x.com", "password1", "user")
        .await
        .unwrap();
    let r = page(&e, "needle", 10, 0).await.unwrap();
    assert_eq!((r.users.len(), r.total), (1, 1));
}

#[tokio::test]
async fn list_users_rejects_short_query() {
    let e = env().await;
    for q in ["ab", "яя", " a "] {
        assert_eq!(
            page(&e, q, 10, 0).await.unwrap_err().code(),
            Code::InvalidArgument
        );
    }
    assert!(page(&e, "яяя", 10, 0).await.is_ok());
}

#[tokio::test]
async fn list_users_escapes_like_wildcards() {
    let e = env().await;
    seed_users(&e, 3).await;
    for q in ["%%%", "___"] {
        assert_eq!(page(&e, q, 10, 0).await.unwrap().total, 0);
    }
}

#[tokio::test]
async fn list_users_rejects_bad_limit_offset_and_unknown_role() {
    let e = env().await;
    for (limit, offset) in [(0, 0), (11, 0), (10, -1)] {
        let err = page(&e, "", limit, offset).await.unwrap_err();
        assert_eq!(err.code(), Code::InvalidArgument);
    }
    let err = e
        .grpc
        .list_users(Request::new(ListUsersRequest {
            query: String::new(),
            role: "root".into(),
            limit: 10,
            offset: 0,
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
async fn admin_ops_reject_non_uuid_user_id() {
    let e = env().await;
    let err = e
        .grpc
        .reset_password(Request::new(ResetPasswordRequest {
            user_id: "nope".into(),
            new_password: "password2".into(),
        }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
    assert_eq!(
        set_active(&e, "nope", false).await.unwrap_err().code(),
        Code::InvalidArgument
    );
}

#[tokio::test]
async fn access_token_carries_email_after_login_and_refresh() {
    let e = env().await;
    let pair = register(&e, "Mixed@Case.com", "password1").await;
    let pem = public_pem(&e).await;
    let email = |t: &str| verify_access(t, &pem).unwrap().email;
    assert_eq!(email(&pair.access_token), "Mixed@Case.com");
    let next = e
        .grpc
        .refresh(Request::new(RefreshRequest {
            refresh_token: pair.refresh_token,
        }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(email(&next.access_token), "Mixed@Case.com");
}

/// A gate whose only slot is held until the returned sender fires, so any
/// login that reaches Argon2 fails with `Unavailable` (Busy).
fn jammed_gate() -> (HashGate, std::sync::mpsc::Sender<()>) {
    let gate = HashGate::new(1, std::time::Duration::from_millis(50));
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let hog = gate.clone();
    tokio::spawn(async move { hog.run(move || wait.recv()).await });
    (gate, release)
}

fn login_from(ip: &str, email: &str, password: &str) -> Request<Credentials> {
    let mut r = creds(email, password);
    r.metadata_mut().insert("x-client-ip", ip.parse().unwrap());
    r
}

#[tokio::test]
async fn throttled_login_never_reaches_argon2_and_hides_account_existence() {
    let (gate, release) = jammed_gate();
    let e = env_with_gate(Some(gate)).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    // Same normalised e-mail in different spellings shares one counter; the
    // account does not exist, which must not matter.
    for email in ["A@b.com", " a@B.com", "a@b.com", "A@B.COM", "a@b.com "] {
        let err = e.grpc.login(creds(email, "x")).await.unwrap_err();
        assert_eq!(err.code(), Code::Unavailable, "{email}");
    }
    let err = e.grpc.login(creds("a@b.com", "x")).await.unwrap_err();
    assert_eq!(err.code(), Code::ResourceExhausted);
    let retry: u64 = err
        .metadata()
        .get("retry-after")
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=900).contains(&retry), "{retry}");
    // Another e-mail is not affected.
    let other = e.grpc.login(creds("c@b.com", "x")).await.unwrap_err();
    assert_eq!(other.code(), Code::Unavailable);
    release.send(()).unwrap();
}

#[tokio::test]
async fn ip_throttle_counts_all_emails_of_one_ip_only() {
    let (gate, release) = jammed_gate();
    let e = env_with_gate(Some(gate)).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    for i in 0..30 {
        let err = e
            .grpc
            .login(login_from("203.0.113.7", &format!("u{i}@b.com"), "x"))
            .await
            .unwrap_err();
        assert_eq!(err.code(), Code::Unavailable, "{i}");
    }
    let err = e
        .grpc
        .login(login_from("203.0.113.7", "fresh@b.com", "x"))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::ResourceExhausted);
    let other_ip = e
        .grpc
        .login(login_from("203.0.113.8", "fresh@b.com", "x"))
        .await
        .unwrap_err();
    assert_eq!(other_ip.code(), Code::Unavailable);
    release.send(()).unwrap();
}

#[tokio::test]
async fn successful_login_clears_the_email_counter() {
    let e = env().await;
    register(&e, "a@b.com", "password1").await;
    for _ in 0..4 {
        let err = e
            .grpc
            .login(creds("a@b.com", "nope-nope"))
            .await
            .unwrap_err();
        assert_eq!(err.code(), Code::Unauthenticated);
    }
    e.grpc.login(creds("a@b.com", "password1")).await.unwrap();
    // Five more failures are allowed again; the sixth attempt is throttled.
    for _ in 0..5 {
        let err = e
            .grpc
            .login(creds("a@b.com", "nope-nope"))
            .await
            .unwrap_err();
        assert_eq!(err.code(), Code::Unauthenticated);
    }
    let err = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::ResourceExhausted);
}

async fn login_n(e: &Env, n: usize) -> Vec<TokenPair> {
    create(e, "a@b.com", "password1", "user").await.unwrap();
    let mut out = Vec::new();
    for _ in 0..n {
        out.push(
            e.grpc
                .login(creds("a@b.com", "password1"))
                .await
                .unwrap()
                .into_inner(),
        );
    }
    out
}

#[tokio::test]
async fn eleventh_session_evicts_the_oldest() {
    let e = env().await;
    let pairs = login_n(&e, 12).await;
    assert_eq!(keys(&e, "sess:*").await.len(), 10);
    assert_eq!(keys(&e, "refresh:*").await.len(), 10);
    for dead in &pairs[..2] {
        let err = e
            .grpc
            .refresh(refresh_req(&dead.refresh_token))
            .await
            .unwrap_err();
        assert_eq!(err.code(), Code::Unauthenticated);
    }
    e.grpc
        .refresh(refresh_req(&pairs[2].refresh_token))
        .await
        .unwrap();
    let usess = keys(&e, "usess:*").await;
    let n: i64 = redis::cmd("ZCARD")
        .arg(&usess[0])
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    assert_eq!(n, 10);
}

#[tokio::test]
async fn legacy_usess_set_is_upgraded_and_still_revoked() {
    let e = env().await;
    let pem = public_pem(&e).await;
    let old = register(&e, "a@b.com", "password1").await;
    let usess = keys(&e, "usess:*").await.remove(0);
    // Turn the index into the old SET shape.
    let _: i64 = redis::cmd("DEL")
        .arg(&usess)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    let _: i64 = redis::cmd("SADD")
        .arg(&usess)
        .arg(sid_of(&old, &pem))
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    let new = e
        .grpc
        .login(creds("a@b.com", "password1"))
        .await
        .unwrap()
        .into_inner();
    let kind: String = redis::cmd("TYPE")
        .arg(&usess)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    assert_eq!(kind, "zset");
    let uid = verify_access(&new.access_token, &pem).unwrap().sub;
    set_active(&e, &uid, false).await.unwrap();
    assert_eq!(keys(&e, "sess:*").await.len(), 0);
}

async fn set_created(e: &Env, pair: &TokenPair, age_secs: i64) {
    let sid = sid_of(pair, &public_pem(e).await);
    let _: i64 = redis::cmd("HSET")
        .arg(common::sessions::sess_key(&sid))
        .arg("created")
        .arg(chrono::Utc::now().timestamp() - age_secs)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
}

#[tokio::test]
async fn refresh_refuses_and_deletes_a_session_older_than_thirty_days() {
    let e = env().await;
    let day = 86_400;
    let young = register(&e, "a@b.com", "password1").await;
    set_created(&e, &young, 29 * day).await;
    let young = e
        .grpc
        .refresh(refresh_req(&young.refresh_token))
        .await
        .unwrap()
        .into_inner();
    set_created(&e, &young, 31 * day).await;
    let err = e
        .grpc
        .refresh(refresh_req(&young.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
    assert_eq!(keys(&e, "sess:*").await.len(), 0);
    assert_eq!(keys(&e, "refresh:*").await.len(), 0);
}

#[tokio::test]
async fn replay_after_grace_revokes_the_session() {
    let e = env().await;
    let first = register(&e, "a@b.com", "password1").await;
    let second = e
        .grpc
        .refresh(refresh_req(&first.refresh_token))
        .await
        .unwrap()
        .into_inner();
    // Pretend the first use was 10 s ago (marker TTL 60 s, grace 5 s).
    let marker = format!("used:{}", tokens::hash_refresh_token(&first.refresh_token));
    let _: i64 = redis::cmd("EXPIRE")
        .arg(&marker)
        .arg(50)
        .query_async(&mut e.rd.clone())
        .await
        .unwrap();
    let err = e
        .grpc
        .refresh(refresh_req(&first.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
    assert_eq!(keys(&e, "sess:*").await.len(), 0);
    let err = e
        .grpc
        .refresh(refresh_req(&second.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
}

#[tokio::test]
async fn database_error_does_not_consume_the_refresh_token() {
    let e = env().await;
    let pair = register(&e, "a@b.com", "password1").await;
    e.pool.close().await;
    let err = e
        .grpc
        .refresh(refresh_req(&pair.refresh_token))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Internal);
    let key = format!(
        "refresh:{}",
        tokens::hash_refresh_token(&pair.refresh_token)
    );
    assert_eq!(keys(&e, &key).await.len(), 1);
    assert_eq!(keys(&e, "used:*").await.len(), 0);
}
