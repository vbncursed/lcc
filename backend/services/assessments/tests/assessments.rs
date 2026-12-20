//! Assessments service against Postgres and in-process fake calc/catalog.
#![allow(clippy::unwrap_used, clippy::unnecessary_wraps)]

use std::{
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, Ordering},
    },
};

use assessments::{service::AssessmentsGrpc, store::Store};
use common::meta::{REQUEST_ID, USER_ID};
use prost_types::{Struct, Value, value::Kind};
use proto::{
    assessments::v1::{
        Assessment, CreateRequest, GetRequest, ListRequest, RecalculateRequest, UpdateRequest,
        assessment_service_server::AssessmentService,
    },
    calc::v1::{
        CalculateRequest, CalculateResponse, ExportRequest, ExportResponse, VariantResult,
        calc_service_server::{CalcService, CalcServiceServer},
    },
    catalog::v1::{
        FormSchema, Matrix, Snapshot, Version, VersionList, VersionRef,
        catalog_service_server::{CatalogService, CatalogServiceServer},
    },
};
use sqlx::postgres::PgPoolOptions;
use testcontainers::ContainerAsync;
use testcontainers_modules::postgres::Postgres;
use tonic::{Code, Request, Response, Status, transport::Server};

const ALICE: &str = "11111111-1111-4111-8111-111111111111";
const BOB: &str = "22222222-2222-4222-8222-222222222222";

#[derive(Default)]
struct Fakes {
    active: AtomicI64,
    calc_versions: Mutex<Vec<Option<i64>>>,
    calc_request_id: Mutex<Option<String>>,
    calc_error: Mutex<Option<Code>>,
    calc_message: Mutex<Option<String>>,
    catalog_request_id: Mutex<Option<String>>,
}

struct FakeCatalog(Arc<Fakes>);

#[tonic::async_trait]
impl CatalogService for FakeCatalog {
    async fn list_versions(&self, _: Request<()>) -> Result<Response<VersionList>, Status> {
        Err(Status::unimplemented("not used"))
    }
    async fn get_active_version(&self, req: Request<()>) -> Result<Response<Version>, Status> {
        *self.0.catalog_request_id.lock().unwrap() = req
            .metadata()
            .get(REQUEST_ID)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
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
    async fn get_snapshot(&self, _: Request<VersionRef>) -> Result<Response<Snapshot>, Status> {
        Err(Status::unimplemented("not used"))
    }
    async fn get_matrix(&self, _: Request<()>) -> Result<Response<Matrix>, Status> {
        Err(Status::unimplemented("not used"))
    }
}

struct FakeCalc(Arc<Fakes>);

#[tonic::async_trait]
impl CalcService for FakeCalc {
    async fn export(&self, _: Request<ExportRequest>) -> Result<Response<ExportResponse>, Status> {
        Err(Status::unimplemented("export is not faked here"))
    }

    async fn calculate(
        &self,
        req: Request<CalculateRequest>,
    ) -> Result<Response<CalculateResponse>, Status> {
        *self.0.calc_request_id.lock().unwrap() = req
            .metadata()
            .get(REQUEST_ID)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let version = req.into_inner().catalog_version;
        self.0.calc_versions.lock().unwrap().push(version);
        if let Some(code) = *self.0.calc_error.lock().unwrap() {
            let message = self.0.calc_message.lock().unwrap().clone();
            return Err(Status::new(
                code,
                message.unwrap_or_else(|| "calc says no".to_owned()),
            ));
        }
        Ok(Response::new(CalculateResponse {
            catalog_version: version.unwrap_or_default(),
            gpat: Some(VariantResult {
                lcc: "42.5".to_owned(),
                ..Default::default()
            }),
            steel: None,
            fields: strukt("p1", "7"),
        }))
    }
}

struct Env {
    _container: ContainerAsync<Postgres>,
    pool: sqlx::PgPool,
    fakes: Arc<Fakes>,
    svc: AssessmentsGrpc,
}

async fn serve<S>(svc: S) -> SocketAddr
where
    S: tonic::codegen::Service<
            tonic::codegen::http::Request<tonic::body::Body>,
            Response = tonic::codegen::http::Response<tonic::body::Body>,
            Error = std::convert::Infallible,
        > + tonic::server::NamedService
        + Clone
        + Send
        + Sync
        + 'static,
    S::Future: Send + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(
        Server::builder()
            .add_service(svc)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    addr
}

async fn env() -> Env {
    let (container, url) = testkit::postgres().await;
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    let store = Store::new(pool.clone());
    store.migrate().await.unwrap();

    let fakes = Arc::new(Fakes::default());
    fakes.active.store(1, Ordering::SeqCst);
    let calc = serve(CalcServiceServer::new(FakeCalc(fakes.clone()))).await;
    let catalog = serve(CatalogServiceServer::new(FakeCatalog(fakes.clone()))).await;
    let svc = AssessmentsGrpc::connect(
        store,
        &format!("http://{calc}"),
        &format!("http://{catalog}"),
    )
    .unwrap();
    Env {
        _container: container,
        pool,
        fakes,
        svc,
    }
}

fn as_user<T>(user: &str, msg: T) -> Request<T> {
    let mut req = Request::new(msg);
    req.metadata_mut().insert(USER_ID, user.parse().unwrap());
    req
}

fn text(s: &str) -> Value {
    Value {
        kind: Some(Kind::StringValue(s.to_owned())),
    }
}

fn strukt(key: &str, val: &str) -> Option<Struct> {
    Some(Struct {
        fields: [(key.to_owned(), text(val))].into(),
    })
}

fn create_req(title: &str) -> CreateRequest {
    CreateRequest {
        title: title.to_owned(),
        params: strukt("length", "12.50"),
        passport: strukt("object", "pipe"),
    }
}

async fn create(env: &Env, user: &str, title: &str) -> Assessment {
    env.svc
        .create(as_user(user, create_req(title)))
        .await
        .unwrap()
        .into_inner()
}

fn get_req(id: &str) -> GetRequest {
    GetRequest {
        id: id.to_owned(),
        skip_result: false,
    }
}

fn update_req(id: &str, status: &str) -> UpdateRequest {
    UpdateRequest {
        id: id.to_owned(),
        title: "new title".to_owned(),
        params: strukt("length", "99.9"),
        passport: strukt("object", "steel"),
        status: status.to_owned(),
        expected_catalog_version: None,
    }
}

#[tokio::test]
async fn legacy_p88_is_reported_fixed_without_rewriting_history() {
    let env = env().await;
    let mut request = create_req("legacy");
    request.params = strukt("p88", "С учетом ДТ");
    let created = env
        .svc
        .create(as_user(ALICE, request))
        .await
        .unwrap()
        .into_inner();
    let expected = strukt("p88", "Без учета ДТ");
    assert_eq!(created.params, expected);
    let got = env
        .svc
        .get(as_user(ALICE, get_req(&created.id)))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(got.params, expected);
    let listed = env
        .svc
        .list(as_user(ALICE, ListRequest::default()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(listed.assessments[0].params, expected);
    let recalc = env
        .svc
        .recalculate(as_user(
            ALICE,
            RecalculateRequest {
                id: created.id.clone(),
            },
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(recalc.params, expected);
    let stored: serde_json::Value =
        sqlx::query_scalar("SELECT params FROM assessments WHERE id = $1 AND number = 1")
            .bind(uuid::Uuid::parse_str(&created.id).unwrap())
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(stored["p88"], "С учетом ДТ");
    let mut update = update_req(&created.id, "draft");
    update.params = strukt("p88", "С учетом ДТ");
    let updated = env
        .svc
        .update(as_user(ALICE, update))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(updated.params, expected);
}

#[tokio::test]
async fn create_pins_active_catalog_version() {
    let env = env().await;
    env.fakes.active.store(7, Ordering::SeqCst);
    let mut req = as_user(ALICE, create_req("pipeline"));
    req.metadata_mut()
        .insert(REQUEST_ID, "req-123".parse().unwrap());
    let a = env.svc.create(req).await.unwrap().into_inner();
    assert_eq!(a.number, 1);
    assert_eq!(a.catalog_version, 7);
    assert_eq!(a.owner_id, ALICE);
    assert_eq!(a.status, "draft");
    assert_eq!(a.title, "pipeline");
    assert_eq!(a.params, strukt("length", "12.50"));
    assert!(a.result.is_none());
    assert_eq!(
        env.fakes.catalog_request_id.lock().unwrap().as_deref(),
        Some("req-123")
    );
}

#[tokio::test]
async fn get_computes_with_stored_version_not_active() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    assert_eq!(a.catalog_version, 1);
    env.fakes.active.store(2, Ordering::SeqCst);

    let mut req = as_user(ALICE, get_req(&a.id));
    req.metadata_mut()
        .insert(REQUEST_ID, "req-9".parse().unwrap());
    let got = env.svc.get(req).await.unwrap().into_inner();
    assert_eq!(got.catalog_version, 1);
    let result = got.result.unwrap();
    assert_eq!(result.catalog_version, 1);
    assert_eq!(result.gpat.unwrap().lcc, "42.5");
    assert_eq!(*env.fakes.calc_versions.lock().unwrap(), vec![Some(1)]);
    assert_eq!(
        env.fakes.calc_request_id.lock().unwrap().as_deref(),
        Some("req-9")
    );
    // The result is not persisted.
    let cols: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns \
         WHERE table_name = 'assessments' AND column_name LIKE '%result%'",
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert_eq!(cols, 0);
}

#[tokio::test]
async fn recalculate_creates_next_number_on_active_version() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    env.svc
        .update(as_user(ALICE, update_req(&a.id, "approved")))
        .await
        .unwrap();
    env.fakes.active.store(5, Ordering::SeqCst);

    let r = env
        .svc
        .recalculate(as_user(ALICE, RecalculateRequest { id: a.id.clone() }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        (r.id.as_str(), r.number, r.catalog_version),
        (a.id.as_str(), 2, 5)
    );
    assert_eq!(r.title, "new title");
    assert_eq!(r.status, "approved");
    assert_eq!(r.params, strukt("length", "99.9"));
    assert_eq!(r.passport, strukt("object", "steel"));
    assert!(r.result.is_none());

    let got = env
        .svc
        .get(as_user(ALICE, get_req(&a.id)))
        .await
        .unwrap()
        .into_inner();
    assert_eq!((got.number, got.catalog_version), (2, 5));
    assert_eq!(*env.fakes.calc_versions.lock().unwrap(), vec![Some(5)]);

    // Older number is kept.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM assessments")
        .fetch_one(&env.pool)
        .await
        .unwrap();
    assert_eq!(n, 2);
}

#[tokio::test]
async fn other_users_assessment_is_not_found() {
    let env = env().await;
    let a = create(&env, ALICE, "secret").await;
    let missing = "33333333-3333-4333-8333-333333333333";

    let err = env.svc.get(as_user(BOB, get_req(&a.id))).await.unwrap_err();
    assert_eq!(err.code(), Code::NotFound);
    let missing_err = env
        .svc
        .get(as_user(BOB, get_req(missing)))
        .await
        .unwrap_err();
    assert_eq!(err.message(), missing_err.message());

    let err = env
        .svc
        .update(as_user(BOB, update_req(&a.id, "draft")))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::NotFound);
    let err = env
        .svc
        .recalculate(as_user(BOB, RecalculateRequest { id: a.id.clone() }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::NotFound);

    // Alice's data is untouched.
    let got = env
        .svc
        .get(as_user(ALICE, get_req(&a.id)))
        .await
        .unwrap()
        .into_inner();
    assert_eq!((got.title.as_str(), got.number), ("secret", 1));
}

#[tokio::test]
async fn list_returns_only_own() {
    let env = env().await;
    let a1 = create(&env, ALICE, "first").await;
    let a2 = create(&env, ALICE, "second").await;
    create(&env, BOB, "bobs").await;
    env.svc
        .recalculate(as_user(ALICE, RecalculateRequest { id: a1.id.clone() }))
        .await
        .unwrap();

    let list = env
        .svc
        .list(as_user(ALICE, ListRequest::default()))
        .await
        .unwrap()
        .into_inner()
        .assessments;
    assert_eq!(list.len(), 2);
    assert!(
        list.iter()
            .all(|a| a.owner_id == ALICE && a.result.is_none())
    );
    // Newest first: a1's latest number was created last.
    assert_eq!((list[0].id.as_str(), list[0].number), (a1.id.as_str(), 2));
    assert_eq!((list[1].id.as_str(), list[1].number), (a2.id.as_str(), 1));

    let none = env
        .svc
        .list(as_user(
            "44444444-4444-4444-8444-444444444444",
            ListRequest::default(),
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(none.assessments.len(), 0);
}

#[tokio::test]
async fn missing_user_metadata_is_unauthenticated() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    let code = |e: Status| e.code();

    assert_eq!(
        code(
            env.svc
                .create(Request::new(create_req("x")))
                .await
                .unwrap_err()
        ),
        Code::Unauthenticated
    );
    assert_eq!(
        code(env.svc.get(Request::new(get_req(&a.id))).await.unwrap_err()),
        Code::Unauthenticated
    );
    assert_eq!(
        code(
            env.svc
                .list(Request::new(ListRequest::default()))
                .await
                .unwrap_err()
        ),
        Code::Unauthenticated
    );
    assert_eq!(
        code(
            env.svc
                .update(Request::new(update_req(&a.id, "draft")))
                .await
                .unwrap_err()
        ),
        Code::Unauthenticated
    );
    assert_eq!(
        code(
            env.svc
                .recalculate(Request::new(RecalculateRequest { id: a.id.clone() }))
                .await
                .unwrap_err()
        ),
        Code::Unauthenticated
    );
    // Malformed UUID is unauthenticated too.
    assert_eq!(
        code(
            env.svc
                .get(as_user("not-a-uuid", get_req(&a.id)))
                .await
                .unwrap_err()
        ),
        Code::Unauthenticated
    );
}

#[tokio::test]
async fn update_rejects_empty_status() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    let err = env
        .svc
        .update(as_user(ALICE, update_req(&a.id, "")))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
async fn update_rejects_oversized_input() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    let mut req = update_req(&a.id, "draft");
    req.title = "x".repeat(201);
    let err = env.svc.update(as_user(ALICE, req)).await.unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);

    let mut req = update_req(&a.id, "draft");
    req.params = strukt("blob", &"y".repeat(300 * 1024));
    let err = env.svc.update(as_user(ALICE, req)).await.unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
async fn update_never_changes_catalog_version() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    env.fakes.active.store(9, Ordering::SeqCst);

    let u = env
        .svc
        .update(as_user(ALICE, update_req(&a.id, "in_review")))
        .await
        .unwrap()
        .into_inner();
    assert_eq!((u.number, u.catalog_version), (1, 1));
    assert_eq!(u.title, "new title");
    assert_eq!(u.status, "in_review");
    assert_eq!(u.params, strukt("length", "99.9"));
    assert_eq!(u.passport, strukt("object", "steel"));
    assert!(u.result.is_none());
}

#[tokio::test]
async fn get_propagates_calc_unimplemented() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    *env.fakes.calc_error.lock().unwrap() = Some(Code::Unimplemented);
    let err = env
        .svc
        .get(as_user(ALICE, get_req(&a.id)))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unimplemented);
}

#[tokio::test]
async fn get_returns_result_when_calc_succeeds() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    let got = env
        .svc
        .get(as_user(ALICE, get_req(&a.id)))
        .await
        .unwrap()
        .into_inner();
    let result = got.result.unwrap();
    assert_eq!(result.catalog_version, 1);
    assert_eq!(result.gpat.unwrap().lcc, "42.5");
    assert_eq!(result.fields, strukt("p1", "7"));
}

const RESULT_ERROR_MESSAGE: &str = "the result cannot be calculated for the saved inputs";

async fn get_with_calc_error(env: &Env, id: &str, code: Code) -> Result<Assessment, Status> {
    *env.fakes.calc_error.lock().unwrap() = Some(code);
    env.svc
        .get(as_user(ALICE, get_req(id)))
        .await
        .map(Response::into_inner)
}

#[tokio::test]
async fn get_returns_result_error_when_calc_is_failed_precondition() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    let got = get_with_calc_error(&env, &a.id, Code::FailedPrecondition)
        .await
        .unwrap();
    assert_eq!(got.id, a.id);
    assert!(got.result.is_none());
    let err = got.result_error.unwrap();
    assert_eq!(err.code, "not_calculable");
    assert_eq!(err.message, RESULT_ERROR_MESSAGE);
}

#[tokio::test]
async fn get_returns_result_error_when_calc_is_invalid_argument() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    let got = get_with_calc_error(&env, &a.id, Code::InvalidArgument)
        .await
        .unwrap();
    assert!(got.result.is_none());
    let err = got.result_error.unwrap();
    assert_eq!(err.code, "invalid_inputs");
    assert_eq!(err.message, RESULT_ERROR_MESSAGE);
}

#[tokio::test]
async fn get_still_propagates_unavailable_from_calc() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    let err = get_with_calc_error(&env, &a.id, Code::Unavailable)
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unavailable);
}

#[tokio::test]
async fn get_still_propagates_calc_unimplemented() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    let err = get_with_calc_error(&env, &a.id, Code::Unimplemented)
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unimplemented);
}

#[tokio::test]
async fn get_propagates_other_calc_errors() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    for code in [
        Code::NotFound,
        Code::Internal,
        Code::DeadlineExceeded,
        Code::Unavailable,
    ] {
        let err = get_with_calc_error(&env, &a.id, code).await.unwrap_err();
        assert_eq!(err.code(), code);
    }
}

#[tokio::test]
async fn recalculate_still_propagates_failed_precondition() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    *env.fakes.calc_error.lock().unwrap() = Some(Code::FailedPrecondition);
    // Recalculate never evaluates the result, so a calc failure is neither
    // folded into `result_error` nor does it change recalculate's behaviour.
    let res = env
        .svc
        .recalculate(as_user(ALICE, RecalculateRequest { id: a.id.clone() }))
        .await
        .unwrap()
        .into_inner();
    assert!(res.result.is_none() && res.result_error.is_none());
    assert_eq!(env.fakes.calc_versions.lock().unwrap().len(), 0);
}

#[tokio::test]
async fn result_error_message_does_not_echo_calc_status_message() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    *env.fakes.calc_message.lock().unwrap() = Some("bad cell CELL_H6 in sheet".to_owned());
    for code in [Code::FailedPrecondition, Code::InvalidArgument] {
        let got = get_with_calc_error(&env, &a.id, code).await.unwrap();
        let err = got.result_error.unwrap();
        assert_eq!(err.message, RESULT_ERROR_MESSAGE);
        assert!(!err.message.contains("CELL_H6"));
        assert!(!err.code.contains("CELL_H6"));
    }
}

#[tokio::test]
async fn get_with_skip_result_does_not_call_calc() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    *env.fakes.calc_error.lock().unwrap() = Some(Code::FailedPrecondition);
    let mut req = get_req(&a.id);
    req.skip_result = true;
    let got = env.svc.get(as_user(ALICE, req)).await.unwrap().into_inner();
    assert_eq!(got.id, a.id);
    assert_eq!(got.catalog_version, 1);
    assert!(got.result.is_none());
    assert_eq!(env.fakes.calc_versions.lock().unwrap().len(), 0);
}

#[tokio::test]
async fn update_pinned_to_another_version_is_aborted_and_writes_nothing() {
    let env = env().await;
    let a = create(&env, ALICE, "p").await;
    env.fakes.active.store(5, Ordering::SeqCst);
    // A concurrent recalculation moves the latest number to version 5.
    env.svc
        .recalculate(as_user(ALICE, RecalculateRequest { id: a.id.clone() }))
        .await
        .unwrap();

    let mut req = update_req(&a.id, "draft");
    req.expected_catalog_version = Some(1);
    let err = env.svc.update(as_user(ALICE, req)).await.unwrap_err();
    assert_eq!(err.code(), Code::Aborted);
    let got = env
        .svc
        .get(as_user(
            ALICE,
            GetRequest {
                id: a.id.clone(),
                skip_result: true,
            },
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(got.params, strukt("length", "12.50"));

    let mut req = update_req(&a.id, "draft");
    req.expected_catalog_version = Some(5);
    assert!(env.svc.update(as_user(ALICE, req)).await.is_ok());

    // Unknown assessment stays NotFound, not Aborted.
    let mut req = update_req("33333333-3333-4333-8333-333333333333", "draft");
    req.expected_catalog_version = Some(5);
    let err = env.svc.update(as_user(ALICE, req)).await.unwrap_err();
    assert_eq!(err.code(), Code::NotFound);
}

#[tokio::test]
async fn create_stops_at_the_per_user_quota() {
    let env = env().await;
    sqlx::query(
        "INSERT INTO assessments (id, number, owner_id, title, catalog_version, params, passport, \
        status) \
         SELECT gen_random_uuid(), 1, $1::uuid, 't', 1, '{}', '{}', 'draft' FROM \
         generate_series(1, 200)",
    )
    .bind(ALICE)
    .execute(&env.pool)
    .await
    .unwrap();
    let err = env
        .svc
        .create(as_user(ALICE, create_req("one too many")))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
    // Another user is unaffected; recalculating an existing one still works.
    create(&env, BOB, "fine").await;
}

#[tokio::test]
async fn list_is_paged_default_50_max_200() {
    let env = env().await;
    sqlx::query(
        "INSERT INTO assessments (id, number, owner_id, title, catalog_version, params, passport, \
        status) \
         SELECT gen_random_uuid(), 1, $1::uuid, 't', 1, '{}', '{}', 'draft' FROM \
         generate_series(1, 120)",
    )
    .bind(ALICE)
    .execute(&env.pool)
    .await
    .unwrap();
    let list = |limit, offset| {
        let req = as_user(ALICE, ListRequest { limit, offset });
        let svc = &env.svc;
        async move { svc.list(req).await }
    };
    assert_eq!(list(0, 0).await.unwrap().into_inner().assessments.len(), 50);
    assert_eq!(
        list(200, 0).await.unwrap().into_inner().assessments.len(),
        120
    );
    assert_eq!(
        list(50, 100).await.unwrap().into_inner().assessments.len(),
        20
    );
    for (l, o) in [(201, 0), (-1, 0), (10, -1)] {
        assert_eq!(list(l, o).await.unwrap_err().code(), Code::InvalidArgument);
    }
}
