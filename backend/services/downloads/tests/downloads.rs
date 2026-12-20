//! Downloads service over real gRPC against Postgres.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

mod support;

use std::time::Duration;

use downloads::service::MAX_FILE_BYTES;
use proto::downloads::v1::GetFileRequest;
use support::{ALICE, BOB, env, page, record, request};
use tonic::Code;

#[tokio::test]
async fn record_then_list_returns_row_with_params() {
    let mut env = env().await;
    let saved = record(&mut env, ALICE, "alice@example.com").await;
    assert!(saved.file_available);
    assert_eq!(saved.size_bytes, 4);

    let listed = env
        .client
        .list(page("", "", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(listed.total, 1);
    let item = &listed.items[0];
    assert_eq!(item.id, saved.id);
    assert_eq!(item.user_email, "alice@example.com");
    assert_eq!(item.catalog_version, 3);
    assert_eq!(item.file_name, "calc.xlsx");
    let params: serde_json::Value = serde_json::from_str(&item.params_json).unwrap();
    assert_eq!(params["region"], "north");
    let created = item.created_at.unwrap().seconds;
    let expires = item.file_expires_at.unwrap().seconds;
    assert_eq!(expires - created, 90 * 24 * 3600);
}

#[tokio::test]
async fn records_large_parameters_and_lists_a_full_page() {
    let mut env = env().await;
    let max = proto::MAX_JOURNAL_PARAMS_BYTES;
    let mut entry = request(ALICE, "alice@example.com", b"xlsx".to_vec());
    entry.params_json = format!(r#"{{"p":"{}"}}"#, "x".repeat(max - 8));
    assert_eq!(entry.params_json.len(), max);
    for _ in 0..10 {
        env.client.record(entry.clone()).await.unwrap();
    }
    let listed = env
        .client
        .list(page("", "", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(listed.items.len(), 10);
    entry.params_json.push(' ');
    assert_eq!(
        env.client.record(entry).await.unwrap_err().code(),
        Code::InvalidArgument
    );
}

#[tokio::test]
async fn list_filters_by_user_and_email_substring() {
    let mut env = env().await;
    record(&mut env, ALICE, "alice@example.com").await;
    record(&mut env, BOB, "bob@example.com").await;

    let by_user = env
        .client
        .list(page(BOB, "", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        (by_user.total, by_user.items[0].user_email.as_str()),
        (1, "bob@example.com")
    );

    let by_text = env
        .client
        .list(page("", " ALICE ", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        (by_text.total, by_text.items[0].user_email.as_str()),
        (1, "alice@example.com")
    );

    let wildcard = env
        .client
        .list(page("", "%%%", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(wildcard.total, 0);
    let underscores = env
        .client
        .list(page("", "___", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(underscores.total, 0);
}

#[tokio::test]
async fn list_pages_by_ten_and_total() {
    let mut env = env().await;
    for i in 0..12 {
        record(&mut env, ALICE, &format!("user{i}@example.com")).await;
    }
    let first = env
        .client
        .list(page("", "", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!((first.items.len(), first.total), (10, 12));
    let second = env
        .client
        .list(page("", "", 10, 10))
        .await
        .unwrap()
        .into_inner();
    assert_eq!((second.items.len(), second.total), (2, 12));
    let beyond = env
        .client
        .list(page("", "", 10, 100))
        .await
        .unwrap()
        .into_inner();
    assert_eq!((beyond.items.len(), beyond.total), (0, 12));
}

#[tokio::test]
async fn list_rejects_query_shorter_than_three_chars_and_limit_over_ten() {
    let mut env = env().await;
    for bad in [
        page("", "ab", 10, 0),
        page("", "яя", 10, 0),
        page("", "", 11, 0),
        page("", "", 0, 0),
        page("", "", 10, -1),
        page("not-a-uuid", "", 10, 0),
    ] {
        let err = env.client.list(bad).await.unwrap_err();
        assert_eq!(err.code(), Code::InvalidArgument);
    }
    env.client.list(page("", "яяя", 10, 0)).await.unwrap();
    env.client.list(page("", "  ", 10, 0)).await.unwrap();
}

#[tokio::test]
async fn get_file_returns_bytes_before_expiry() {
    let mut env = env().await;
    let saved = record(&mut env, ALICE, "alice@example.com").await;
    let file = env
        .client
        .get_file(GetFileRequest { id: saved.id })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        (file.file_name.as_str(), file.data.as_slice()),
        ("calc.xlsx", &b"xlsx"[..])
    );
}

#[tokio::test]
async fn get_file_after_expiry_is_failed_precondition() {
    let mut env = env().await;
    let saved = record(&mut env, ALICE, "alice@example.com").await;
    sqlx::query("UPDATE downloads SET file_expires_at = now() - interval '1 second'")
        .execute(&env.pool)
        .await
        .unwrap();
    let err = env
        .client
        .get_file(GetFileRequest {
            id: saved.id.clone(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);

    let listed = env
        .client
        .list(page("", "", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert!(!listed.items[0].file_available);

    // A removed blob with a future expiry is the same answer.
    sqlx::query("UPDATE downloads SET file_expires_at = now() + interval '1 day'")
        .execute(&env.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM download_files")
        .execute(&env.pool)
        .await
        .unwrap();
    let err = env
        .client
        .get_file(GetFileRequest { id: saved.id })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
}

#[tokio::test]
async fn get_file_unknown_id_is_not_found_and_bad_id_is_invalid() {
    let mut env = env().await;
    let err = env
        .client
        .get_file(GetFileRequest {
            id: ALICE.to_owned(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::NotFound);
    let err = env
        .client
        .get_file(GetFileRequest { id: "x".to_owned() })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
async fn record_rejects_malformed_requests() {
    let mut env = env().await;
    let mut bad_user = request("x", "a@b.c", vec![1]);
    bad_user.user_id = "x".to_owned();
    let mut bad_json = request(ALICE, "a@b.c", vec![1]);
    bad_json.params_json = "{".to_owned();
    let mut no_email = request(ALICE, "", vec![1]);
    no_email.user_email.clear();
    let mut no_version = request(ALICE, "a@b.c", vec![1]);
    no_version.catalog_version = 0;
    for bad in [
        bad_user,
        bad_json,
        no_email,
        no_version,
        request(ALICE, "a@b.c", Vec::new()),
    ] {
        let err = env.client.record(bad).await.unwrap_err();
        assert_eq!(err.code(), Code::InvalidArgument);
    }
}

#[tokio::test]
async fn record_accepts_a_16_mib_file() {
    let mut env = env().await;
    let file = vec![7_u8; MAX_FILE_BYTES];
    let saved = env
        .client
        .record(request(ALICE, "a@b.c", file))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(saved.size_bytes, i64::try_from(MAX_FILE_BYTES).unwrap());
    let back = env
        .client
        .get_file(GetFileRequest { id: saved.id })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(back.data.len(), MAX_FILE_BYTES);
}

#[tokio::test]
async fn file_at_the_exact_expiry_is_unavailable() {
    let mut env = env().await;
    let saved = record(&mut env, ALICE, "alice@example.com").await;
    // Documents current behavior: GetFile refuses at expires <= now, while the purge
    // deletes only expires < now, so the blob may linger briefly after it is unavailable.
    sqlx::query("UPDATE downloads SET file_expires_at = now()")
        .execute(&env.pool)
        .await
        .unwrap();
    let err = env
        .client
        .get_file(GetFileRequest { id: saved.id })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
}

#[tokio::test]
async fn record_and_get_file_are_limited_to_n_concurrent() {
    let mut env = env().await;
    let saved = record(&mut env, ALICE, "alice@example.com").await;
    let held = env.slots.clone().acquire_many_owned(4).await.unwrap();
    let wait = Duration::from_millis(300);
    let mut c = env.client.clone();
    let blocked = tokio::time::timeout(wait, c.record(request(ALICE, "a@x.y", b"x".to_vec())));
    assert!(blocked.await.is_err(), "record ran with every permit held");
    let mut c = env.client.clone();
    let id = saved.id.clone();
    let blocked = tokio::time::timeout(wait, c.get_file(GetFileRequest { id }));
    assert!(
        blocked.await.is_err(),
        "get_file ran with every permit held"
    );
    drop(held);
    env.client
        .get_file(GetFileRequest { id: saved.id })
        .await
        .unwrap();
}
