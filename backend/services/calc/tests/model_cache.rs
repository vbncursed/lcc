//! Model cache against an in-process fake catalog.
#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting)] // why: test code

mod common;

use std::sync::{Arc, atomic::Ordering};

use calc::{
    error::CalcError,
    model_cache::{MAX_CONCURRENT_BUILDS, ModelCache},
};
use common::{
    catalog::{self, FakeState},
    mini_tables, snapshot_of,
};
use tonic::{Code, Status};

/// Versions 1..=5 exist; each snapshot takes 50 ms so builds overlap.
async fn start() -> (Arc<FakeState>, ModelCache) {
    let (state, client) = catalog::start(&[1, 2, 3, 4, 5], 1).await;
    state.delay_ms.store(50, Ordering::SeqCst);
    (state, ModelCache::new(client))
}

#[tokio::test]
async fn model_cache_builds_each_version_once() {
    let (state, cache) = start().await;
    let cache = Arc::new(cache);
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let cache = cache.clone();
            tokio::spawn(async move { cache.get(Some(1), None).await })
        })
        .collect();
    let mut models = Vec::new();
    for t in tasks {
        models.push(t.await.unwrap().unwrap());
    }
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 1);
    assert!(models.windows(2).all(|w| Arc::ptr_eq(&w[0], &w[1])));

    // `None` resolves the active version (1) and is served from the cache.
    cache.get(None, Some("rid")).await.unwrap();
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 1);

    // A failed build is not cached; the next call retries.
    state.fail_next_snapshot.store(true, Ordering::SeqCst);
    let err = cache.get(Some(2), None).await.err().unwrap();
    assert_eq!(Status::from(err).code(), Code::Unavailable);
    cache.get(Some(2), None).await.unwrap();
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 3);

    // At most two models are kept: 1 is evicted once 3 arrives.
    cache.get(Some(3), None).await.unwrap();
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 4);
    cache.get(Some(1), None).await.unwrap();
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 5);
}

#[tokio::test]
async fn model_cache_drops_snapshot_after_build() {
    let (_, cache) = start().await;
    let snapshot = Arc::new(snapshot_of(&mini_tables()));
    let weak = Arc::downgrade(&snapshot);
    let model = cache
        .get_with_source(7, async move { Ok::<_, CalcError>(snapshot) })
        .await
        .unwrap();
    assert!(
        weak.upgrade().is_none(),
        "snapshot must not outlive the build"
    );
    drop(model);
}

#[tokio::test]
async fn concurrent_builds_of_different_versions_are_limited() {
    let (state, cache) = start().await;
    let cache = Arc::new(cache);
    let tasks: Vec<_> = (1..=5)
        .map(|v| {
            let cache = cache.clone();
            tokio::spawn(async move { cache.get(Some(v), None).await.map(|_| ()) })
        })
        .collect();
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 5);
    let peak = state.peak_in_flight.load(Ordering::SeqCst);
    assert!(peak <= MAX_CONCURRENT_BUILDS, "peak {peak} fetches at once");
}
