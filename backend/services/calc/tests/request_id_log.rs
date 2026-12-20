//! A log line emitted inside a handler carries the request id sent by the client.
#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting)] // why: test code

use std::sync::{Arc, Mutex, OnceLock};

#[path = "common/mod.rs"]
mod fixtures;

use calc::{connect::connect_lazy, model_cache::ModelCache, service::CalcServiceImpl};
use common::meta::REQUEST_ID;
use fixtures::{catalog::start, mini_tables_with};
use proto::calc::v1::{
    CalculateRequest, ExportRequest, calc_service_client::CalcServiceClient,
    calc_service_server::CalcServiceServer,
};
use tonic::{Code, Request, transport::Server};
use tracing_subscriber::fmt::{self, MakeWriter};

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Buf {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Buf {
    type Writer = Buf;
    fn make_writer(&'a self) -> Buf {
        self.clone()
    }
}

/// One global subscriber for the binary; every test reads its own lines by id.
fn log() -> &'static Buf {
    static BUF: OnceLock<Buf> = OnceLock::new();
    BUF.get_or_init(|| {
        let buf = Buf::default();
        tracing::subscriber::set_global_default(
            fmt::fmt().json().with_writer(buf.clone()).finish(),
        )
        .unwrap();
        buf
    })
}

fn lines() -> Vec<String> {
    let out = String::from_utf8(log().0.lock().unwrap().clone()).unwrap();
    out.lines().map(str::to_owned).collect()
}

async fn serve(cache: ModelCache) -> CalcServiceClient<tonic::transport::Channel> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(
        Server::builder()
            .trace_fn(common::telemetry::grpc_span)
            .add_service(CalcServiceServer::new(CalcServiceImpl::new(cache)))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    CalcServiceClient::connect(format!("http://{addr}"))
        .await
        .unwrap()
}

fn with_id(id: &str, version: i64) -> Request<CalculateRequest> {
    let mut req = Request::new(CalculateRequest {
        params: None,
        catalog_version: Some(version),
    });
    req.metadata_mut().insert(REQUEST_ID, id.parse().unwrap());
    req
}

#[tokio::test]
async fn handler_log_lines_carry_the_request_id() {
    log();
    // Catalog address that refuses connections -> handler logs "catalog unavailable".
    let dead = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_addr = dead.local_addr().unwrap();
    drop(dead);
    let cache = ModelCache::new(connect_lazy(&format!("http://{dead_addr}")).unwrap());
    let mut client = serve(cache).await;

    let status = client
        .calculate(with_id("rid-from-gateway-7", 1))
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::Unavailable);

    let all = lines();
    let line = all
        .iter()
        .find(|l| l.contains("catalog unavailable") && l.contains("rid-from-gateway-7"))
        .unwrap_or_else(|| panic!("no handler log line in: {all:?}"));
    assert!(
        line.contains(r#""request_id":"rid-from-gateway-7""#),
        "{line}"
    );
}

#[tokio::test]
async fn request_id_appears_in_calc_error_log() {
    log();
    let (state, catalog) = start(&[1], 1).await;
    *state.tables.lock().unwrap() = Some(mini_tables_with("1/0"));
    let mut client = serve(ModelCache::new(catalog)).await;

    let status = client
        .calculate(with_id("rid-calc-err-9", 1))
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::FailedPrecondition);
    assert!(!status.message().contains("H5"), "{}", status.message());
    assert!(!status.message().contains("#DIV/0!"));

    let all = lines();
    let line = all
        .iter()
        .find(|l| l.contains("model produced an invalid result") && l.contains("rid-calc-err-9"))
        .unwrap_or_else(|| panic!("no calc error log line in: {all:?}"));
    assert!(line.contains("H5"), "{line}");
    assert!(line.contains(r#""request_id":"rid-calc-err-9""#), "{line}");
}

#[tokio::test]
async fn malformed_export_tables_log_details_with_request_id() {
    log();
    let (state, catalog) = start(&[1], 1).await;
    let (mut parts, cells) = fixtures::export_tables_rows();
    parts.retain(|r| r["part"] != 1); // a gap in the chunks of xl/big.bin
    let mut tables = mini_tables_with("1");
    tables.insert("__export_template".to_owned(), parts);
    tables.insert("__export_cells".to_owned(), cells);
    *state.tables.lock().unwrap() = Some(tables);
    let mut client = serve(ModelCache::new(catalog)).await;

    let status = client
        .calculate(with_id("rid-bad-export-3", 1))
        .await
        .unwrap_err();
    assert_eq!(status.code(), Code::FailedPrecondition);
    assert_eq!(status.message(), "the catalog does not cover this request");

    let all = lines();
    let line = all
        .iter()
        .find(|l| l.contains("catalog gap") && l.contains("rid-bad-export-3"))
        .unwrap_or_else(|| panic!("no catalog gap log line in: {all:?}"));
    assert!(line.contains("xl/big.bin"), "{line}");
    assert!(line.contains("part 1 is missing"), "{line}");
    assert!(
        line.contains(r#""request_id":"rid-bad-export-3""#),
        "{line}"
    );
}

#[tokio::test]
async fn export_error_details_go_to_log_with_request_id() {
    log();
    let (state, catalog) = start(&[1], 1).await;
    *state.tables.lock().unwrap() = Some(fixtures::export::tables_with("1/0"));
    let mut client = serve(ModelCache::new(catalog)).await;

    let mut req = Request::new(ExportRequest {
        params: None,
        catalog_version: Some(1),
    });
    req.metadata_mut()
        .insert(REQUEST_ID, "rid-export-err-4".parse().unwrap());
    let status = client.export(req).await.unwrap_err();
    assert_eq!(status.code(), Code::FailedPrecondition);
    assert_eq!(
        status.message(),
        "the catalog model cannot be evaluated for these inputs"
    );

    let all = lines();
    let line = all
        .iter()
        .find(|l| l.contains("model produced an invalid result") && l.contains("rid-export-err-4"))
        .unwrap_or_else(|| panic!("no export error log line in: {all:?}"));
    assert!(line.contains("A2") && line.contains("#DIV/0!"), "{line}");
    assert!(
        line.contains(r#""request_id":"rid-export-err-4""#),
        "{line}"
    );
}
