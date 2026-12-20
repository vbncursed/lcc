//! In-process fake upstream services and an HTTP test harness.
#![allow(dead_code, clippy::unwrap_used)]

use std::sync::{Arc, Mutex};

use axum::{Router, body::Body, http::Request};
use ed25519_dalek::{
    SigningKey,
    pkcs8::{EncodePrivateKey, EncodePublicKey, spki::der::pem::LineEnding},
};
use gateway::{
    app::{self, Clients, Keys, Urls},
    errors::ApiError,
    sessions::{CookieCfg, SessionCheck},
};
use http_body_util::BodyExt;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header};
use prost_types::{Struct, Value as PValue, value::Kind};
use proto::{
    assessments::v1::{
        Assessment, CreateRequest, GetRequest, ListRequest, ListResponse, RecalculateRequest,
        UpdateRequest,
        assessment_service_server::{AssessmentService, AssessmentServiceServer},
    },
    auth::v1::{
        CreateUserRequest, Credentials, ListUsersRequest, ListUsersResponse, LogoutRequest,
        PublicKey, RefreshRequest, ResetPasswordRequest, SetActiveRequest, TokenPair, User,
        auth_service_server::{AuthService, AuthServiceServer},
    },
    calc::v1::{
        CalculateRequest, CalculateResponse, ExportRequest, ExportResponse, VariantResult,
        calc_service_server::{CalcService, CalcServiceServer},
    },
    catalog::v1::{
        FormSchema, Matrix, Snapshot, Version, VersionList, VersionRef,
        catalog_service_server::{CatalogService, CatalogServiceServer},
    },
    downloads::v1::download_service_server::DownloadServiceServer,
};
use serde_json::{Value, json};
use tonic::{Code, Request as TReq, Response, Status, transport::Server};
use tower::ServiceExt;

mod downloads;
pub use downloads::DownloadsFake;
use downloads::FakeDownloads;

pub const SID: &str = "sid-1";
pub const USER: &str = "11111111-1111-4111-8111-111111111111";

/// What a fake saw on one call.
#[derive(Clone, Debug)]
pub struct Seen<T> {
    pub msg: T,
    pub request_id: Option<String>,
    pub user_id: Option<String>,
}

fn seen<T>(req: TReq<T>) -> Seen<T> {
    let get = |k: &str| {
        req.metadata()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    Seen {
        request_id: get("x-request-id"),
        user_id: get("x-user-id"),
        msg: req.into_inner(),
    }
}

#[derive(Default)]
pub struct Fakes {
    pub calc: Mutex<Option<Seen<CalculateRequest>>>,
    pub calc_error: Mutex<Option<Code>>,
    pub export: Mutex<Option<Seen<ExportRequest>>>,
    /// Makes the fake `Export` fail with this status.
    pub export_error: Mutex<Option<Status>>,
    /// Replaces the default fake `Export` response.
    pub export_reply: Mutex<Option<ExportResponse>>,
    /// Replaces the `fields` of the fake calc response.
    pub calc_fields: Mutex<Option<Struct>>,
    pub list: Mutex<Option<Seen<ListRequest>>>,
    pub update: Mutex<Option<Seen<UpdateRequest>>>,
    pub get_error: Mutex<Option<Code>>,
    /// Returned as `result_error` by Get when set.
    pub get_result_error: Mutex<Option<proto::assessments::v1::ResultError>>,
    pub get_skip: Mutex<Vec<bool>>,
    pub create: Mutex<Option<Seen<CreateRequest>>>,
    pub schema_versions: Mutex<Vec<Option<i64>>>,
    /// Id the fake `GetActiveVersion` answers with (2 when unset).
    pub active_version: Mutex<Option<i64>>,
    /// Replaces [`form_schema`] when set.
    pub schema: Mutex<Option<Struct>>,
    /// Reply of the fake `GetMatrix`; "unimplemented" when unset.
    pub matrix: Mutex<Option<Result<Matrix, Status>>>,
    /// Session ids passed to the fake `Logout`.
    pub logouts: Mutex<Vec<String>>,
    /// Refresh token the fake `Refresh` received.
    pub refresh_seen: Mutex<Option<String>>,
    /// Names of the `CreateUser` / `SetActive` calls the fake auth received.
    pub admin_calls: Mutex<Vec<String>>,
    /// Makes the fake `ResetPassword` / `SetActive` fail with this status.
    pub admin_error: Mutex<Option<Status>>,
    /// Set by the fake `SetActive(false)`: [`Live`] sessions then report "gone".
    pub ended: Arc<std::sync::atomic::AtomicBool>,
    /// Calls of `get_snapshot`: only `calc` may fetch snapshots.
    pub snapshot_calls: std::sync::atomic::AtomicUsize,
    /// What the fake `downloads` service received and how it answers.
    pub downloads: DownloadsFake,
}

fn s(v: &str) -> PValue {
    PValue {
        kind: Some(Kind::StringValue(v.to_owned())),
    }
}

fn list(v: Vec<PValue>) -> PValue {
    PValue {
        kind: Some(Kind::ListValue(prost_types::ListValue { values: v })),
    }
}

fn obj(fields: Vec<(&str, PValue)>) -> PValue {
    PValue {
        kind: Some(Kind::StructValue(Struct {
            fields: fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        })),
    }
}

fn field(
    id: &str,
    mode: &str,
    kind: &str,
    options: &[&str],
    initial: PValue,
) -> Vec<(&'static str, PValue)> {
    vec![
        ("id", s(id)),
        (
            "row",
            PValue {
                kind: Some(Kind::NumberValue(1.0)),
            },
        ),
        ("group", s("g")),
        ("subgroup", s("sg")),
        ("label", s(&format!("label {id}"))),
        ("hint", s("")),
        ("mode", s(mode)),
        ("kind", s(kind)),
        ("options", list(options.iter().map(|o| s(o)).collect())),
        ("initial", initial),
        (
            "derived",
            PValue {
                kind: Some(Kind::BoolValue(false)),
            },
        ),
        (
            "advanced",
            PValue {
                kind: Some(Kind::BoolValue(false)),
            },
        ),
    ]
}

fn plain(id: &str, mode: &str, kind: &str, options: &[&str], initial: &str) -> PValue {
    obj(field(id, mode, kind, options, s(initial)))
}

/// A derived field: computed by the backend, no sample value in the schema.
fn derived(id: &str, mode: &str, kind: &str, options: &[&str]) -> Vec<(&'static str, PValue)> {
    let null = PValue {
        kind: Some(Kind::NullValue(0)),
    };
    let mut f = field(id, mode, kind, options, null);
    f.retain(|(k, _)| *k != "derived");
    f.push((
        "derived",
        PValue {
            kind: Some(Kind::BoolValue(true)),
        },
    ));
    f
}

fn dependent(id: &str, parent: &str, map: &[(&str, &[&str])], initial: &str) -> PValue {
    let mut f = field(id, "input", "select", &[], s(initial));
    let map = map
        .iter()
        .map(|(k, v)| (*k, list(v.iter().map(|o| s(o)).collect())))
        .collect();
    f.push((
        "options_by",
        obj(vec![("depends_on", s(parent)), ("map", obj(map))]),
    ));
    obj(f)
}

/// A complete schema v2 covering every mode.
pub fn form_schema() -> Struct {
    let ten = list((0..10).map(|_| s("0.1")).collect());
    let Some(Kind::StructValue(st)) = obj(vec![
        (
            "schema_version",
            PValue {
                kind: Some(Kind::NumberValue(2.0)),
            },
        ),
        (
            "fields",
            list(vec![
                plain("p88", "input", "select", &["Без учета ДТ"], "Без учета ДТ"),
                plain("n1", "input", "number", &[], "1"),
                plain("sel", "input", "select", &["a", "b"], "a"),
                plain("txt", "input", "text", &[], ""),
                plain("free", "input", "select", &[], ""),
                obj(derived("ref", "reference", "text", &[])),
                obj(derived("ovr", "override", "number", &[])),
                // Override whose default cell is a literal constant.
                plain("ovc", "override", "number", &[], "5"),
                // Derived parent without a sample value and its dependent.
                obj(derived("d1", "override", "select", &["x", "y"])),
                {
                    let mut f = field("d2", "input", "select", &[], s("1"));
                    f.push((
                        "options_by",
                        obj(vec![
                            ("depends_on", s("d1")),
                            ("map", obj(vec![("x", list(vec![s("1")]))])),
                        ]),
                    ));
                    obj(f)
                },
                plain("q1", "input", "select", &["x", "y"], "x"),
                dependent("q2", "q1", &[("x", &["1"])], "1"),
                plain(
                    "p22",
                    "input",
                    "select",
                    &["Нефть / Газ", "Вода"],
                    "Нефть / Газ",
                ),
                dependent(
                    "p25",
                    "p22",
                    &[("Нефть / Газ", &["16", "40"]), ("Вода", &["10"])],
                    "40",
                ),
                dependent(
                    "p26",
                    "p25",
                    &[
                        ("16", &["25", "32"]),
                        ("40", &["50", "80"]),
                        ("10", &["20"]),
                    ],
                    "50",
                ),
                {
                    let mut f = field("ser", "series", "number", &[], ten);
                    f.retain(|(k, _)| *k != "advanced");
                    f.push((
                        "advanced",
                        PValue {
                            kind: Some(Kind::BoolValue(true)),
                        },
                    ));
                    obj(f)
                },
            ]),
        ),
    ])
    .kind
    else {
        unreachable!()
    };
    st
}

struct FakeCatalog(Arc<Fakes>);

#[tonic::async_trait]
impl CatalogService for FakeCatalog {
    async fn list_versions(&self, _: TReq<()>) -> Result<Response<VersionList>, Status> {
        Ok(Response::new(VersionList {
            versions: vec![Version {
                id: 2,
                source: "Excel".into(),
                active: true,
                created_at: Some(prost_types::Timestamp {
                    seconds: 1_700_000_000,
                    nanos: 0,
                }),
            }],
        }))
    }
    async fn get_active_version(&self, _: TReq<()>) -> Result<Response<Version>, Status> {
        Ok(Response::new(Version {
            id: self.0.active_version.lock().unwrap().unwrap_or(2),
            active: true,
            ..Version::default()
        }))
    }
    async fn get_form_schema(&self, r: TReq<VersionRef>) -> Result<Response<FormSchema>, Status> {
        let v = r.into_inner().version;
        self.0.schema_versions.lock().unwrap().push(v);
        if v == Some(404) {
            return Err(Status::not_found("catalog version 404 not found"));
        }
        Ok(Response::new(FormSchema {
            version: v.unwrap_or(2),
            schema: Some(
                self.0
                    .schema
                    .lock()
                    .unwrap()
                    .clone()
                    .unwrap_or_else(form_schema),
            ),
        }))
    }
    async fn get_snapshot(&self, _: TReq<VersionRef>) -> Result<Response<Snapshot>, Status> {
        self.0
            .snapshot_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(Status::unimplemented("unused"))
    }
    async fn get_matrix(&self, _: TReq<()>) -> Result<Response<Matrix>, Status> {
        match self.0.matrix.lock().unwrap().clone() {
            Some(reply) => reply.map(Response::new),
            None => Err(Status::unimplemented("unused")),
        }
    }
}

struct FakeCalc(Arc<Fakes>);

#[tonic::async_trait]
impl CalcService for FakeCalc {
    async fn export(&self, r: TReq<ExportRequest>) -> Result<Response<ExportResponse>, Status> {
        *self.0.export.lock().unwrap() = Some(seen(r));
        if let Some(st) = self.0.export_error.lock().unwrap().clone() {
            return Err(st);
        }
        let reply = self.0.export_reply.lock().unwrap().clone();
        Ok(Response::new(reply.unwrap_or_else(|| ExportResponse {
            xlsx: b"PK\x03\x04fake".to_vec(),
            file_name: "lcc-2026-10-26.xlsx".into(),
            catalog_version: 2,
            effective_params: None,
        })))
    }

    async fn calculate(
        &self,
        r: TReq<CalculateRequest>,
    ) -> Result<Response<CalculateResponse>, Status> {
        let seen = seen(r);
        let version = seen.msg.catalog_version.unwrap_or(2);
        *self.0.calc.lock().unwrap() = Some(seen);
        if let Some(code) = *self.0.calc_error.lock().unwrap() {
            return Err(Status::new(code, "secret upstream detail"));
        }
        Ok(Response::new(CalculateResponse {
            catalog_version: version,
            gpat: Some(VariantResult {
                lcc: "42.5".into(),
                ..Default::default()
            }),
            steel: None,
            fields: Some(
                self.0
                    .calc_fields
                    .lock()
                    .unwrap()
                    .clone()
                    .unwrap_or_else(default_fields),
            ),
        }))
    }
}

fn state(entries: &[(&str, PValue)]) -> PValue {
    PValue {
        kind: Some(Kind::StructValue(Struct {
            fields: entries
                .iter()
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect(),
        })),
    }
}

pub fn pstr(s: &str) -> PValue {
    PValue {
        kind: Some(Kind::StringValue(s.to_owned())),
    }
}

pub fn plist(items: &[&str]) -> PValue {
    PValue {
        kind: Some(Kind::ListValue(prost_types::ListValue {
            values: items.iter().map(|s| pstr(s)).collect(),
        })),
    }
}

/// `fields` shape of calc: `id -> { default?, effective? }`.
pub fn fields_struct(entries: &[(&str, PValue)]) -> Struct {
    Struct {
        fields: entries
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
    }
}

pub fn field_state(entries: &[(&str, PValue)]) -> PValue {
    state(entries)
}

fn default_fields() -> Struct {
    fields_struct(&[
        (
            "p37",
            state(&[("default", pstr("20")), ("effective", pstr("5"))]),
        ),
        ("p25", state(&[("effective", pstr("10"))])),
    ])
}

struct FakeAssessments(Arc<Fakes>);

fn assessment(id: &str) -> Assessment {
    Assessment {
        id: id.to_owned(),
        owner_id: USER.to_owned(),
        title: "t".into(),
        number: 1,
        catalog_version: 3,
        status: "draft".into(),
        ..Default::default()
    }
}

#[tonic::async_trait]
impl AssessmentService for FakeAssessments {
    async fn create(&self, r: TReq<CreateRequest>) -> Result<Response<Assessment>, Status> {
        *self.0.create.lock().unwrap() = Some(seen(r));
        Ok(Response::new(assessment("a1")))
    }
    async fn get(&self, r: TReq<GetRequest>) -> Result<Response<Assessment>, Status> {
        let msg = r.into_inner();
        self.0.get_skip.lock().unwrap().push(msg.skip_result);
        let id = msg.id;
        if let Some(code) = *self.0.get_error.lock().unwrap() {
            return Err(Status::new(code, "no such assessment"));
        }
        let mut a = assessment(&id);
        a.result_error
            .clone_from(&self.0.get_result_error.lock().unwrap());
        Ok(Response::new(a))
    }
    async fn list(&self, r: TReq<ListRequest>) -> Result<Response<ListResponse>, Status> {
        *self.0.list.lock().unwrap() = Some(seen(r));
        Ok(Response::new(ListResponse {
            assessments: vec![assessment("a1")],
        }))
    }
    async fn update(&self, r: TReq<UpdateRequest>) -> Result<Response<Assessment>, Status> {
        let seen = seen(r);
        let id = seen.msg.id.clone();
        *self.0.update.lock().unwrap() = Some(seen);
        Ok(Response::new(assessment(&id)))
    }
    async fn recalculate(
        &self,
        r: TReq<RecalculateRequest>,
    ) -> Result<Response<Assessment>, Status> {
        Ok(Response::new(assessment(&r.into_inner().id)))
    }
}

fn fake_pair() -> TokenPair {
    TokenPair {
        access_token: "acc".into(),
        refresh_token: "ref".into(),
        access_expires_at: Some(prost_types::Timestamp {
            seconds: 1_700_000_000,
            nanos: 0,
        }),
    }
}

/// Admin id the fake knows (so a test can disable "someone else").
pub const OTHER: &str = "22222222-2222-4222-8222-222222222222";

fn fake_user(id: &str, email: &str, role: &str, active: bool) -> User {
    User {
        id: id.into(),
        email: email.into(),
        role: role.into(),
        active,
        created_at: Some(prost_types::Timestamp {
            seconds: 1_700_000_000,
            nanos: 0,
        }),
    }
}

struct FakeAuth(String, Arc<Fakes>);

#[tonic::async_trait]
impl AuthService for FakeAuth {
    async fn login(&self, r: TReq<Credentials>) -> Result<Response<TokenPair>, Status> {
        if r.get_ref().password == "wrong" {
            return Err(Status::unauthenticated("bad credentials"));
        }
        if r.get_ref().password == "throttled" {
            let mut s = Status::resource_exhausted("too many attempts, try again later");
            s.metadata_mut()
                .insert("retry-after", "120".parse().unwrap());
            return Err(s);
        }
        Ok(Response::new(fake_pair()))
    }
    async fn refresh(&self, r: TReq<RefreshRequest>) -> Result<Response<TokenPair>, Status> {
        let token = r.into_inner().refresh_token;
        *self.1.refresh_seen.lock().unwrap() = Some(token.clone());
        if token == "reused" {
            return Err(Status::unauthenticated("invalid refresh token"));
        }
        Ok(Response::new(fake_pair()))
    }
    async fn logout(&self, r: TReq<LogoutRequest>) -> Result<Response<()>, Status> {
        self.1
            .logouts
            .lock()
            .unwrap()
            .push(r.into_inner().session_id);
        Ok(Response::new(()))
    }
    async fn get_public_key(&self, _: TReq<()>) -> Result<Response<PublicKey>, Status> {
        Ok(Response::new(PublicKey {
            pem: self.0.clone(),
            algorithm: "EdDSA".into(),
        }))
    }
    async fn create_user(&self, r: TReq<CreateUserRequest>) -> Result<Response<User>, Status> {
        let m = r.into_inner();
        self.1
            .admin_calls
            .lock()
            .unwrap()
            .push("create_user".into());
        if m.email == "dup@x.y" {
            return Err(Status::already_exists("email is already registered"));
        }
        if m.password.len() < 8 {
            return Err(Status::invalid_argument(
                "password must be at least 8 characters",
            ));
        }
        Ok(Response::new(fake_user(OTHER, &m.email, &m.role, true)))
    }
    async fn list_users(
        &self,
        r: TReq<ListUsersRequest>,
    ) -> Result<Response<ListUsersResponse>, Status> {
        let m = r.into_inner();
        self.1.admin_calls.lock().unwrap().push("list_users".into());
        if !m.role.is_empty() && m.role != "user" && m.role != "admin" {
            return Err(Status::invalid_argument("role must be user or admin"));
        }
        let all = [
            fake_user(USER, "boss@x.y", "admin", true),
            fake_user(OTHER, "alice@x.y", "user", true),
        ];
        let matching: Vec<User> = all
            .into_iter()
            .filter(|u| u.email.contains(&m.query) && (m.role.is_empty() || u.role == m.role))
            .collect();
        let total = i64::try_from(matching.len()).unwrap();
        let users = matching
            .into_iter()
            .skip(usize::try_from(m.offset).unwrap())
            .take(usize::try_from(m.limit).unwrap())
            .collect();
        Ok(Response::new(ListUsersResponse { users, total }))
    }
    async fn reset_password(&self, r: TReq<ResetPasswordRequest>) -> Result<Response<()>, Status> {
        let m = r.into_inner();
        self.1
            .admin_calls
            .lock()
            .unwrap()
            .push("reset_password".into());
        if let Some(st) = self.1.admin_error.lock().unwrap().clone() {
            return Err(st);
        }
        if m.new_password.len() < 8 {
            return Err(Status::invalid_argument(
                "password must be at least 8 characters",
            ));
        }
        Ok(Response::new(()))
    }
    async fn set_active(&self, r: TReq<SetActiveRequest>) -> Result<Response<User>, Status> {
        let m = r.into_inner();
        self.1.admin_calls.lock().unwrap().push("set_active".into());
        if let Some(st) = self.1.admin_error.lock().unwrap().clone() {
            return Err(st);
        }
        if !m.active {
            self.1
                .ended
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(Response::new(fake_user(
            &m.user_id,
            "alice@x.y",
            "user",
            m.active,
        )))
    }
}

async fn serve<S>(svc: S) -> String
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
    format!("http://{addr}")
}

pub fn signing_key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

pub fn public_pem(key: &SigningKey) -> String {
    key.verifying_key()
        .to_public_key_pem(LineEnding::LF)
        .unwrap()
}

/// Signs `{sub, exp}` with an Ed25519 key (no `role` claim, like pre-role tokens).
pub fn token_with(key: &SigningKey, sub: &str, exp: i64) -> String {
    sign(key, &json!({"sub": sub, "exp": exp, "sid": SID}))
}

fn sign(key: &SigningKey, claims: &Value) -> String {
    let pem = key.to_pkcs8_pem(LineEnding::LF).unwrap();
    jsonwebtoken::encode(
        &Header::new(Algorithm::EdDSA),
        claims,
        &EncodingKey::from_ed_pem(pem.as_bytes()).unwrap(),
    )
    .unwrap()
}

pub fn now() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
}

/// Stand-in session store where every session is alive.
pub struct AllLive;

#[tonic::async_trait]
impl SessionCheck for AllLive {
    async fn exists(&self, _: &str) -> Result<bool, ApiError> {
        Ok(true)
    }
}

/// Sessions that are alive until the fake auth disables a user.
pub struct Live(pub Arc<std::sync::atomic::AtomicBool>);

#[tonic::async_trait]
impl SessionCheck for Live {
    async fn exists(&self, _: &str) -> Result<bool, ApiError> {
        Ok(!self.0.load(std::sync::atomic::Ordering::SeqCst))
    }
}

pub const COOKIE: CookieCfg = CookieCfg {
    max_age_secs: 604_800,
    secure: true,
};

pub struct Harness {
    pub app: Router,
    pub fakes: Arc<Fakes>,
    pub key: SigningKey,
    pub keys: Keys,
}

pub struct Reply {
    pub status: u16,
    pub headers: axum::http::HeaderMap,
    pub body: Value,
    /// Body bytes as received (binary responses).
    pub raw: Vec<u8>,
}

impl Harness {
    pub async fn new() -> Self {
        Self::with_keys(true).await
    }

    pub async fn with_keys(loaded: bool) -> Self {
        Self::build_with(loaded, |f| Arc::new(Live(f.ended.clone()))).await
    }

    pub async fn build(loaded: bool, sessions: Arc<dyn SessionCheck>) -> Self {
        Self::build_with(loaded, |_| sessions).await
    }

    pub async fn build_with(
        loaded: bool,
        sessions: impl FnOnce(&Fakes) -> Arc<dyn SessionCheck>,
    ) -> Self {
        let fakes = Arc::new(Fakes::default());
        let sessions = sessions(&fakes);
        let key = signing_key(7);
        let auth = serve(AuthServiceServer::new(FakeAuth(
            public_pem(&key),
            fakes.clone(),
        )))
        .await;
        let catalog = serve(CatalogServiceServer::new(FakeCatalog(fakes.clone()))).await;
        let calc = serve(CalcServiceServer::new(FakeCalc(fakes.clone()))).await;
        let asm = serve(AssessmentServiceServer::new(FakeAssessments(fakes.clone()))).await;
        let dl = serve(DownloadServiceServer::new(FakeDownloads(fakes.clone()))).await;
        let clients = Clients::connect_lazy(&Urls {
            auth: &auth,
            catalog: &catalog,
            calc: &calc,
            assessments: &asm,
            downloads: &dl,
        })
        .unwrap();
        let keys = if loaded {
            Keys::with_key(DecodingKey::from_ed_pem(public_pem(&key).as_bytes()).unwrap())
        } else {
            Keys::empty()
        };
        let (app, _) = app::build(clients, keys.clone(), sessions, COOKIE);
        Self {
            app,
            fakes,
            key,
            keys,
        }
    }

    /// Token of `sub` with an explicit `role` claim.
    pub fn token_for(&self, sub: &str, role: &str) -> String {
        sign(
            &self.key,
            &json!({"sub": sub, "exp": now() + 600, "sid": SID, "role": role}),
        )
    }

    /// Token of `USER` carrying an `email` claim.
    pub fn token_with_email(&self, email: &str) -> String {
        sign(
            &self.key,
            &json!({"sub": USER, "exp": now() + 600, "sid": SID, "email": email}),
        )
    }

    pub fn token(&self) -> String {
        token_with(&self.key, USER, now() + 600)
    }

    pub async fn send(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> Reply {
        let mut b = Request::builder().method(method).uri(path);
        if let Some(t) = token {
            b = b.header("authorization", format!("Bearer {t}"));
        }
        if body.is_some() {
            b = b.header("content-type", "application/json");
        }
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        let req = b
            .body(Body::from(body.unwrap_or_default().to_owned()))
            .unwrap();
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
        Reply {
            status,
            headers,
            body,
            raw: bytes.to_vec(),
        }
    }

    /// Authenticated POST/PUT/GET with the harness token.
    pub async fn auth(&self, method: &str, path: &str, body: Option<&str>) -> Reply {
        let t = self.token();
        self.send(method, path, Some(&t), &[], body).await
    }
}

/// `POST /api/v1/calc` with `params` (raw JSON) as the form values.
pub async fn calc(h: &Harness, params: &str) -> Reply {
    let body = format!(r#"{{"params":{params}}}"#);
    h.auth("POST", "/api/v1/calc", Some(&body)).await
}

/// The `details.field` of an error reply.
pub fn error_field(r: &Reply) -> &Value {
    &r.body["details"]["field"]
}
