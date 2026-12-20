#![allow(clippy::unwrap_used)]

use ed25519_dalek::pkcs8::EncodePrivateKey;

use super::*;

/// Simulates the race of R-02 deterministically: the account is disabled
/// after the password check, so `issue_pair` meets an inactive user.
#[tokio::test]
async fn session_opened_for_a_user_disabled_meanwhile_is_revoked() {
    let (_pg, url) = testkit::postgres().await;
    let store = Store::new(sqlx::PgPool::connect(&url).await.unwrap());
    store.migrate().await.unwrap();
    let (_rd, rurl) = testkit::redis().await;
    let sessions = Sessions::connect(&rurl, tokens::REFRESH_TTL_SECS)
        .await
        .unwrap();
    let id = store.create_user("a@b.com", "hash", "user").await.unwrap();
    let pem = ed25519_dalek::SigningKey::from_bytes(&[7; 32])
        .to_pkcs8_pem(ed25519_dalek::pkcs8::spki::der::pem::LineEnding::LF)
        .unwrap();
    let signer = TokenSigner::from_pem(&pem).unwrap();
    let grpc = AuthGrpc::new(store.clone(), sessions, signer).unwrap();

    grpc.issue_pair(id, "user", "a@b.com").await.unwrap();
    store.set_active(id, false).await.unwrap();
    // The revoke of set_active ran earlier; this login's session is created after it.
    let err = grpc.issue_pair(id, "user", "a@b.com").await.unwrap_err();
    assert!(matches!(err, AuthError::InvalidCredentials));
    let live: Vec<String> = redis::cmd("KEYS")
        .arg("sess:*")
        .query_async(
            &mut redis::Client::open(rurl)
                .unwrap()
                .get_multiplexed_async_connection()
                .await
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(live.is_empty(), "{live:?}");
}
