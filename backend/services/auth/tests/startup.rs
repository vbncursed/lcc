//! `startup::build` against real Postgres and Redis.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

use auth::{config::Config, service::AuthGrpc, startup};
use ed25519_dalek::{
    SigningKey,
    pkcs8::{EncodePrivateKey, spki::der::pem::LineEnding},
};
use proto::auth::v1::{Credentials, auth_service_server::AuthService};
use tonic::Request;

fn config(database_url: &str, redis_url: &str, admin: bool) -> Config {
    let pem = SigningKey::from_bytes(&[7; 32])
        .to_pkcs8_pem(LineEnding::LF)
        .unwrap()
        .to_string();
    Config::load(&|k| match k {
        "AUTH_SIGNING_KEY_PEM" => Some(pem.clone()),
        "DATABASE_URL" => Some(database_url.to_owned()),
        "REDIS_URL" => Some(redis_url.to_owned()),
        "ADMIN_EMAIL" if admin => Some("root@b.com".to_owned()),
        "ADMIN_PASSWORD" if admin => Some("password1".to_owned()),
        _ => None,
    })
    .unwrap()
}

/// Postgres and Redis URLs; the containers live as long as the first element.
async fn backends() -> ((impl Sized, impl Sized), String, String) {
    let (pg, url) = testkit::postgres().await;
    let (rd, redis) = testkit::redis().await;
    ((pg, rd), url, redis)
}

async fn login(service: &AuthGrpc) -> Result<(), tonic::Status> {
    let creds = Credentials {
        email: "root@b.com".into(),
        password: "password1".into(),
    };
    service.login(Request::new(creds)).await.map(|_| ())
}

#[tokio::test]
async fn build_creates_the_configured_first_admin() {
    let (_containers, url, redis) = backends().await;

    let service = startup::build(config(&url, &redis, true)).await.unwrap();

    assert!(login(&service).await.is_ok());
}

#[tokio::test]
async fn build_without_admin_variables_creates_no_user() {
    let (_containers, url, redis) = backends().await;

    let service = startup::build(config(&url, &redis, false)).await.unwrap();

    assert!(login(&service).await.is_err());
}
