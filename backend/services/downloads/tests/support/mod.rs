//! Shared setup: a real Postgres and a gRPC client in front of the service.
#![allow(clippy::unwrap_used, dead_code)] // why: test support; a panic is the failure report

use std::{sync::Arc, time::Duration};

use downloads::{
    service::{DownloadsGrpc, MAX_MESSAGE_BYTES},
    store::Store,
};
use proto::downloads::v1::{
    Download, ListRequest, RecordRequest, download_service_client::DownloadServiceClient,
    download_service_server::DownloadServiceServer,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use testcontainers::ContainerAsync;
use testcontainers_modules::postgres::Postgres;
use tokio::sync::Semaphore;
use tonic::transport::{Channel, Server};

pub const ALICE: &str = "11111111-1111-4111-8111-111111111111";
pub const BOB: &str = "22222222-2222-4222-8222-222222222222";

pub struct Env {
    _container: ContainerAsync<Postgres>,
    pub pool: PgPool,
    pub client: DownloadServiceClient<Channel>,
    pub slots: Arc<Semaphore>,
}

/// Service without the background purge.
pub async fn env() -> Env {
    env_with(None).await
}

/// Service whose background purge ticks every `purge` when given.
pub async fn env_with(purge: Option<Duration>) -> Env {
    let (container, url) = testkit::postgres().await;
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    let store = Store::new(pool.clone());
    store.migrate().await.unwrap();

    let mut service = DownloadsGrpc::new(store, 90);
    if let Some(every) = purge {
        service = service.with_purge(every);
    }
    let slots = service.file_slots();
    let server = DownloadServiceServer::new(service)
        .max_decoding_message_size(MAX_MESSAGE_BYTES)
        .max_encoding_message_size(MAX_MESSAGE_BYTES);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(
        Server::builder()
            .add_service(server)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let channel = Channel::from_shared(format!("http://{addr}"))
        .unwrap()
        .connect_lazy();
    let client = DownloadServiceClient::new(channel)
        .max_decoding_message_size(MAX_MESSAGE_BYTES)
        .max_encoding_message_size(MAX_MESSAGE_BYTES);
    Env {
        _container: container,
        pool,
        client,
        slots,
    }
}

pub fn request(user: &str, email: &str, file: Vec<u8>) -> RecordRequest {
    RecordRequest {
        user_id: user.to_owned(),
        user_email: email.to_owned(),
        catalog_version: 3,
        params_json: r#"{"region":"north","length":12.5}"#.to_owned(),
        file_name: "calc.xlsx".to_owned(),
        file,
    }
}

pub async fn record(env: &mut Env, user: &str, email: &str) -> Download {
    env.client
        .record(request(user, email, b"xlsx".to_vec()))
        .await
        .unwrap()
        .into_inner()
}

pub fn page(user: &str, query: &str, limit: i64, offset: i64) -> ListRequest {
    ListRequest {
        user_id: user.to_owned(),
        query: query.to_owned(),
        limit,
        offset,
    }
}
