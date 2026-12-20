//! Summary, per-user counts and the purge of expired files.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

mod support;

use std::time::Duration;

use chrono::Utc;
use proto::downloads::v1::{CountByUsersRequest, GetFileRequest, SummaryRequest};
use support::{ALICE, BOB, env, env_with, page, record};
use tonic::Code;
use uuid::Uuid;

const CAROL: &str = "33333333-3333-4333-8333-333333333333";

fn ids(list: &[&str]) -> CountByUsersRequest {
    CountByUsersRequest {
        user_ids: list.iter().map(|s| (*s).to_owned()).collect(),
    }
}

#[tokio::test]
async fn summary_reports_the_configured_retention_days() {
    let mut env = env().await; // the harness configures 90 days
    let s = env
        .client
        .summary(SummaryRequest {})
        .await
        .unwrap()
        .into_inner();
    assert_eq!(s.retention_days, 90);
}

#[tokio::test]
async fn summary_counts_totals_and_top_users_in_order() {
    let mut env = env().await;
    for _ in 0..3 {
        record(&mut env, BOB, "bob@example.com").await;
    }
    for _ in 0..2 {
        record(&mut env, ALICE, "alice@example.com").await;
    }
    record(&mut env, CAROL, "carol@example.com").await;
    // Expired files stop counting as stored, the rows stay.
    sqlx::query(
        "DELETE FROM download_files WHERE download_id = (SELECT id FROM downloads LIMIT 1)",
    )
    .execute(&env.pool)
    .await
    .unwrap();

    let s = env
        .client
        .summary(SummaryRequest {})
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        (s.total_downloads, s.active_users, s.stored_bytes),
        (6, 3, 5 * 4)
    );
    let top: Vec<_> = s
        .top_users
        .iter()
        .map(|u| (u.user_email.as_str(), u.count))
        .collect();
    assert_eq!(
        top,
        [
            ("bob@example.com", 3),
            ("alice@example.com", 2),
            ("carol@example.com", 1)
        ]
    );
    assert_eq!(s.top_users[0].user_id, BOB);
}

#[tokio::test]
async fn summary_top_users_cap_at_ten_with_ties_by_email() {
    let mut env = env().await;
    for i in (0..12).rev() {
        let user = Uuid::new_v4().to_string();
        record(&mut env, &user, &format!("user{i:02}@example.com")).await;
    }
    let s = env
        .client
        .summary(SummaryRequest {})
        .await
        .unwrap()
        .into_inner();
    assert_eq!(s.top_users.len(), 10);
    assert_eq!(s.top_users[0].user_email, "user00@example.com");
    assert_eq!(s.top_users[9].user_email, "user09@example.com");
}

#[tokio::test]
async fn summary_per_day_has_30_entries_with_zeros() {
    let mut env = env().await;
    record(&mut env, ALICE, "alice@example.com").await;
    sqlx::query("UPDATE downloads SET created_at = now() - interval '3 days'")
        .execute(&env.pool)
        .await
        .unwrap();
    record(&mut env, ALICE, "alice@example.com").await;
    record(&mut env, ALICE, "alice@example.com").await;

    let s = env
        .client
        .summary(SummaryRequest {})
        .await
        .unwrap()
        .into_inner();
    assert_eq!(s.per_day.len(), 30);
    let today = Utc::now().date_naive();
    assert_eq!(s.per_day[29].date, today.to_string());
    assert_eq!(
        s.per_day[0].date,
        (today - chrono::Days::new(29)).to_string()
    );
    let counts: Vec<_> = s.per_day.iter().map(|d| d.count).collect();
    assert_eq!(counts.iter().sum::<i64>(), 3);
    assert_eq!((counts[26], counts[29], counts[28]), (1, 2, 0));
}

#[tokio::test]
async fn summary_of_an_empty_journal_is_zeros() {
    let mut env = env().await;
    let s = env
        .client
        .summary(SummaryRequest {})
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        (s.total_downloads, s.active_users, s.stored_bytes),
        (0, 0, 0)
    );
    assert_eq!((s.per_day.len(), s.top_users.len()), (30, 0));
}

#[tokio::test]
async fn count_by_users_returns_only_requested_users() {
    let mut env = env().await;
    record(&mut env, ALICE, "alice@example.com").await;
    record(&mut env, ALICE, "alice@example.com").await;
    record(&mut env, BOB, "bob@example.com").await;

    let got = env
        .client
        .count_by_users(ids(&[ALICE, CAROL]))
        .await
        .unwrap()
        .into_inner();
    let mut counts: Vec<_> = got
        .counts
        .iter()
        .map(|c| (c.user_id.as_str(), c.count))
        .collect();
    counts.sort_unstable();
    assert_eq!(counts, [(ALICE, 2), (CAROL, 0)]);
    let none = env
        .client
        .count_by_users(ids(&[]))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(none.counts.len(), 0);
}

#[tokio::test]
async fn count_by_users_rejects_more_than_ten_ids_and_bad_ids() {
    let mut env = env().await;
    let many: Vec<String> = (0..11).map(|_| Uuid::new_v4().to_string()).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    for bad in [ids(&many), ids(&[ALICE, "nope"])] {
        let err = env.client.count_by_users(bad).await.unwrap_err();
        assert_eq!(err.code(), Code::InvalidArgument);
    }
    env.client.count_by_users(ids(&many[..10])).await.unwrap();
}

async fn expire_first(env: &support::Env) {
    sqlx::query(
        "UPDATE downloads SET file_expires_at = now() - interval '1 second' \
         WHERE id = (SELECT id FROM downloads ORDER BY created_at LIMIT 1)",
    )
    .execute(&env.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn purge_expired_deletes_files_keeps_metadata() {
    let mut env = env().await;
    let old = record(&mut env, ALICE, "alice@example.com").await;
    let fresh = record(&mut env, BOB, "bob@example.com").await;
    expire_first(&env).await;

    let store = downloads::store::Store::new(env.pool.clone());
    assert_eq!(store.purge_expired().await.unwrap(), 1);
    assert_eq!(store.purge_expired().await.unwrap(), 0);

    let listed = env
        .client
        .list(page("", "", 10, 0))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(listed.total, 2);
    let available = |id: &str| {
        listed
            .items
            .iter()
            .find(|d| d.id == id)
            .unwrap()
            .file_available
    };
    assert!(!available(&old.id));
    assert!(available(&fresh.id));
    let err = env
        .client
        .get_file(GetFileRequest { id: old.id })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
    env.client
        .get_file(GetFileRequest { id: fresh.id })
        .await
        .unwrap();
}

#[tokio::test]
async fn purge_keeps_unexpired_files() {
    let mut env = env().await;
    record(&mut env, ALICE, "alice@example.com").await;
    let store = downloads::store::Store::new(env.pool.clone());
    assert_eq!(store.purge_expired().await.unwrap(), 0);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM download_files")
        .fetch_one(&env.pool)
        .await
        .unwrap();
    assert_eq!(left, 1);
}

#[tokio::test]
async fn background_task_purges_on_its_interval() {
    let mut env = env_with(Some(Duration::from_millis(200))).await;
    record(&mut env, ALICE, "alice@example.com").await;
    expire_first(&env).await;
    for _ in 0..50 {
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM download_files")
            .fetch_one(&env.pool)
            .await
            .unwrap();
        if left == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("expired file was not purged");
}

#[tokio::test]
async fn purges_expired_files_right_after_start() {
    let mut env = env().await;
    record(&mut env, ALICE, "alice@example.com").await;
    expire_first(&env).await;
    // A period far longer than the test: only the immediate first tick can purge.
    let _task = downloads::purge::PurgeTask::spawn(
        downloads::store::Store::new(env.pool.clone()),
        Duration::from_hours(24),
    );
    for _ in 0..50 {
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM download_files")
            .fetch_one(&env.pool)
            .await
            .unwrap();
        if left == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("expired file was not purged at start");
}
