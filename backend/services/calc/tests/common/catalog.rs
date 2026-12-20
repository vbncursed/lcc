//! In-process fake catalog serving a mini snapshot, with call counters.
#![allow(clippy::unwrap_used)]

use std::{
    collections::{BTreeMap, HashSet},
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use ::common::meta::REQUEST_ID;
use calc::connect::CatalogClient;
use proto::catalog::v1::{
    FormSchema, Matrix, Snapshot, Version, VersionList, VersionRef,
    catalog_service_server::{CatalogService, CatalogServiceServer},
};
use serde_json::Value;
use tonic::{Request, Response, Status, transport::Server};

use super::{mini_tables, snapshot_of};

#[derive(Default)]
pub struct FakeState {
    pub known: Mutex<HashSet<i64>>,
    pub active: AtomicI64,
    pub snapshot_calls: AtomicUsize,
    pub active_calls: AtomicUsize,
    pub fail_next_snapshot: AtomicBool,
    pub delay_ms: AtomicUsize,
    pub in_flight: AtomicUsize,
    pub peak_in_flight: AtomicUsize,
    pub last_request_id: Mutex<Option<String>>,
    /// Tables served for every known version; mini model when `None`.
    pub tables: Mutex<Option<BTreeMap<String, Vec<Value>>>>,
}

struct FakeCatalog(Arc<FakeState>);

#[tonic::async_trait]
impl CatalogService for FakeCatalog {
    async fn list_versions(&self, _: Request<()>) -> Result<Response<VersionList>, Status> {
        Err(Status::unimplemented("not used"))
    }

    async fn get_active_version(&self, req: Request<()>) -> Result<Response<Version>, Status> {
        self.0.active_calls.fetch_add(1, Ordering::SeqCst);
        record_request_id(&self.0, &req);
        Ok(Response::new(Version {
            id: self.0.active.load(Ordering::SeqCst),
            active: true,
            ..Default::default()
        }))
    }

    async fn get_form_schema(
        &self,
        _: Request<VersionRef>,
    ) -> Result<Response<FormSchema>, Status> {
        Err(Status::unimplemented("not used"))
    }

    async fn get_matrix(&self, _: Request<()>) -> Result<Response<Matrix>, Status> {
        Err(Status::unimplemented("not used"))
    }

    async fn get_snapshot(&self, req: Request<VersionRef>) -> Result<Response<Snapshot>, Status> {
        self.0.snapshot_calls.fetch_add(1, Ordering::SeqCst);
        record_request_id(&self.0, &req);
        let now = self.0.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.0.peak_in_flight.fetch_max(now, Ordering::SeqCst);
        let delay = self.0.delay_ms.load(Ordering::SeqCst) as u64;
        if delay > 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        self.0.in_flight.fetch_sub(1, Ordering::SeqCst);
        if self.0.fail_next_snapshot.swap(false, Ordering::SeqCst) {
            return Err(Status::unavailable("boom"));
        }
        let version = req.into_inner().version.unwrap_or_default();
        let known = self.0.known.lock().unwrap().contains(&version);
        if !known {
            return Err(Status::not_found(format!(
                "catalog version {version} not found"
            )));
        }
        let tables = self
            .0
            .tables
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(mini_tables);
        Ok(Response::new(Snapshot {
            version,
            ..snapshot_of(&tables)
        }))
    }
}

fn record_request_id<T>(state: &FakeState, req: &Request<T>) {
    let id = req
        .metadata()
        .get(REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    *state.last_request_id.lock().unwrap() = id;
}

pub async fn start(versions: &[i64], active: i64) -> (Arc<FakeState>, CatalogClient) {
    let state = Arc::new(FakeState::default());
    state.known.lock().unwrap().extend(versions.iter().copied());
    state.active.store(active, Ordering::SeqCst);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let svc = CatalogServiceServer::new(FakeCatalog(state.clone()));
    tokio::spawn(
        Server::builder()
            .add_service(svc)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let client = calc::connect::connect_lazy(&format!("http://{addr}")).unwrap();
    (state, client)
}
