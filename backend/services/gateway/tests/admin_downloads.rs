//! Admin users page and export journal endpoints, against fake upstreams.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: shared support module
mod support;

use std::sync::atomic::Ordering;

use proto::downloads::v1::{DayCount, Download, FileResponse, SummaryResponse, UserCount};
use support::{Harness, OTHER, Reply, USER};
use tonic::Status;

const ID: &str = "33333333-3333-4333-8333-333333333333";

async fn get(h: &Harness, path: &str) -> Reply {
    let t = h.token_for(USER, "admin");
    h.send("GET", path, Some(&t), &[], None).await
}

fn download(id: &str, user: &str, email: &str) -> Download {
    Download {
        id: id.into(),
        user_id: user.into(),
        user_email: email.into(),
        created_at: Some(prost_types::Timestamp {
            seconds: 1_700_000_000,
            nanos: 0,
        }),
        catalog_version: 7,
        params_json: r#"{"n1":5}"#.into(),
        file_name: "lcc.xlsx".into(),
        size_bytes: 3,
        file_expires_at: Some(prost_types::Timestamp {
            seconds: 1_707_776_000,
            nanos: 0,
        }),
        file_available: true,
    }
}

fn count(id: &str, n: i64) -> UserCount {
    UserCount {
        user_id: id.into(),
        user_email: String::new(),
        count: n,
    }
}

#[tokio::test]
async fn users_page_returns_items_total_and_counts() {
    let h = Harness::new().await;
    *h.fakes.downloads.counts.lock().unwrap() = vec![count(OTHER, 4)];
    let r = get(&h, "/api/v1/admin/users?limit=1&offset=1").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body["total"], 2);
    let items = r.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["email"], "alice@x.y");
    assert_eq!(items[0]["downloads_count"], 4);
    assert_eq!(*h.fakes.downloads.counted.lock().unwrap(), [OTHER]);
}

#[tokio::test]
async fn users_query_shorter_than_three_chars_is_400() {
    let h = Harness::new().await;
    for q in ["ab", "%D1%8F%D1%8F", "%20a%20"] {
        let r = get(&h, &format!("/api/v1/admin/users?query={q}")).await;
        assert_eq!(r.status, 400, "{q}");
        assert_eq!(r.body["details"]["field"], "query");
    }
    assert!(h.fakes.admin_calls.lock().unwrap().is_empty());
    let ok = get(&h, "/api/v1/admin/users?query=%D1%8F%D1%8F%D1%8F").await;
    assert_eq!(ok.status, 200);
    assert_eq!(ok.body["total"], 0);
}

#[tokio::test]
async fn users_limit_over_ten_or_zero_is_400() {
    let h = Harness::new().await;
    for q in ["limit=11", "limit=0", "limit=-1", "offset=-1"] {
        let r = get(&h, &format!("/api/v1/admin/users?{q}")).await;
        assert_eq!(r.status, 400, "{q}");
    }
    assert_eq!(get(&h, "/api/v1/admin/users?limit=10").await.status, 200);
    let past = get(&h, "/api/v1/admin/users?offset=50").await;
    assert_eq!((past.status, past.body["total"].clone()), (200, 2.into()));
}

#[tokio::test]
async fn users_counts_are_null_when_downloads_is_down() {
    let h = Harness::new().await;
    h.fakes.downloads.down.store(true, Ordering::SeqCst);
    let r = get(&h, "/api/v1/admin/users").await;
    assert_eq!(r.status, 200);
    let items = r.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|u| u["downloads_count"].is_null()));
}

#[tokio::test]
async fn summary_returns_totals_and_30_days() {
    let h = Harness::new().await;
    *h.fakes.downloads.summary.lock().unwrap() = SummaryResponse {
        total_downloads: 12,
        active_users: 2,
        stored_bytes: 4096,
        per_day: (0..30)
            .map(|i| DayCount {
                date: format!("2026-10-{:02}", i % 28 + 1),
                count: i,
            })
            .collect(),
        top_users: vec![UserCount {
            user_id: OTHER.into(),
            user_email: "alice@x.y".into(),
            count: 9,
        }],
        retention_days: 90,
    };
    let r = get(&h, "/api/v1/admin/downloads/summary").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body["total_downloads"], 12);
    assert_eq!(r.body["stored_bytes"], 4096);
    assert_eq!(r.body["per_day"].as_array().unwrap().len(), 30);
    assert_eq!(r.body["per_day"][1]["count"], 1);
    assert_eq!(r.body["top_users"][0]["user_email"], "alice@x.y");
}

#[tokio::test]
async fn summary_includes_retention_days() {
    let h = Harness::new().await;
    h.fakes.downloads.summary.lock().unwrap().retention_days = 90;
    let r = get(&h, "/api/v1/admin/downloads/summary").await;
    assert_eq!(r.body["retention_days"], 90);
}

#[tokio::test]
async fn downloads_list_pages_and_filters() {
    let h = Harness::new().await;
    *h.fakes.downloads.items.lock().unwrap() = vec![
        download(ID, USER, "boss@x.y"),
        download("44444444-4444-4444-8444-444444444444", OTHER, "alice@x.y"),
        download("55555555-5555-4555-8555-555555555555", OTHER, "alice@x.y"),
    ];
    let all = get(&h, "/api/v1/admin/downloads?limit=2").await;
    assert_eq!(all.body["total"], 3);
    assert_eq!(all.body["items"].as_array().unwrap().len(), 2);
    let first = &all.body["items"][0];
    assert_eq!(first["params"]["n1"], 5);
    assert_eq!(first["catalog_version"], 7);
    assert_eq!(first["file_available"], true);
    assert!(first["created_at"].as_str().unwrap().ends_with('Z'));
    let by_user = get(&h, &format!("/api/v1/admin/downloads?user_id={OTHER}")).await;
    assert_eq!(by_user.body["total"], 2);
    let by_mail = get(&h, "/api/v1/admin/downloads?query=boss").await;
    assert_eq!(by_mail.body["total"], 1);
    for bad in ["user_id=nope", "query=ab", "limit=11", "limit=0"] {
        let r = get(&h, &format!("/api/v1/admin/downloads?{bad}")).await;
        assert_eq!(r.status, 400, "{bad}");
    }
}

#[tokio::test]
async fn downloads_list_with_unreadable_params_is_500() {
    let h = Harness::new().await;
    let mut broken = download(ID, USER, "boss@x.y");
    broken.params_json = "{".into();
    *h.fakes.downloads.items.lock().unwrap() = vec![broken];
    let r = get(&h, "/api/v1/admin/downloads").await;
    assert_eq!(r.status, 500);
    assert_eq!(r.body["code"], "internal");
}

#[tokio::test]
async fn download_file_streams_xlsx_no_store() {
    let h = Harness::new().await;
    *h.fakes.downloads.file.lock().unwrap() = Some(FileResponse {
        file_name: "lcc-2026-10-30.xlsx".into(),
        data: b"PK-data".to_vec(),
    });
    let r = get(&h, &format!("/api/v1/admin/downloads/{ID}/file")).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.raw, b"PK-data");
    assert_eq!(r.headers["cache-control"], "no-store");
    assert!(
        r.headers["content-type"]
            .to_str()
            .unwrap()
            .contains("spreadsheetml")
    );
    assert_eq!(
        r.headers["content-disposition"],
        "attachment; filename=\"lcc-2026-10-30.xlsx\""
    );
}

#[tokio::test]
async fn download_file_expired_is_410() {
    let h = Harness::new().await;
    *h.fakes.downloads.file_error.lock().unwrap() = Some(Status::failed_precondition("expired"));
    let r = get(&h, &format!("/api/v1/admin/downloads/{ID}/file")).await;
    assert_eq!((r.status, r.body["code"].as_str()), (410, Some("gone")));
}

#[tokio::test]
async fn download_file_unknown_is_404() {
    let h = Harness::new().await;
    let r = get(&h, &format!("/api/v1/admin/downloads/{ID}/file")).await;
    assert_eq!(r.status, 404);
}

#[tokio::test]
async fn download_file_bad_id_is_400() {
    let h = Harness::new().await;
    let r = get(&h, "/api/v1/admin/downloads/nope/file").await;
    assert_eq!(r.status, 400);
}

#[tokio::test]
async fn downloads_endpoints_require_admin() {
    let h = Harness::new().await;
    let user = h.token_for(OTHER, "user");
    for p in [
        "/api/v1/admin/downloads".to_owned(),
        "/api/v1/admin/downloads/summary".to_owned(),
        format!("/api/v1/admin/downloads/{ID}/file"),
    ] {
        assert_eq!(h.send("GET", &p, None, &[], None).await.status, 401, "{p}");
        assert_eq!(
            h.send("GET", &p, Some(&user), &[], None).await.status,
            403,
            "{p}"
        );
    }
}

#[tokio::test]
async fn users_query_longer_than_254_bytes_is_400() {
    let h = Harness::new().await;
    for (len, status) in [(255, 400), (254, 200)] {
        let r = get(
            &h,
            &format!("/api/v1/admin/users?query={}", "a".repeat(len)),
        )
        .await;
        assert_eq!(r.status, status, "{len}");
        if status == 400 {
            assert_eq!(r.body["details"]["field"], "query");
        }
    }
}

#[tokio::test]
async fn downloads_query_longer_than_254_bytes_is_400() {
    let h = Harness::new().await;
    for (len, status) in [(255, 400), (254, 200)] {
        let path = format!("/api/v1/admin/downloads?query={}", "a".repeat(len));
        let r = get(&h, &path).await;
        assert_eq!(r.status, status, "{len}");
        if status == 400 {
            assert_eq!(r.body["details"]["field"], "query");
        }
    }
}

#[tokio::test]
async fn users_query_two_cyrillic_chars_is_400() {
    let h = Harness::new().await;
    let two = get(&h, "/api/v1/admin/users?query=%D1%8F%D1%8F").await;
    assert_eq!(two.status, 400);
    assert_eq!(two.body["details"]["field"], "query");
    let three = get(&h, "/api/v1/admin/users?query=%D1%8F%D1%8F%D1%8F").await;
    assert_eq!(three.status, 200);
}

#[tokio::test]
async fn downloads_query_two_cyrillic_chars_is_400() {
    let h = Harness::new().await;
    let two = get(&h, "/api/v1/admin/downloads?query=%D1%8F%D1%8F").await;
    assert_eq!(two.status, 400);
    assert_eq!(two.body["details"]["field"], "query");
    let three = get(&h, "/api/v1/admin/downloads?query=%D1%8F%D1%8F%D1%8F").await;
    assert_eq!(three.status, 200);
}
