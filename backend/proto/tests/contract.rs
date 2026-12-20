//! Contract checks for the generated gRPC code.
//!
//! Most of the value here is at compile time: the stub service
//! implementations pin every RPC's request and response type, and the struct
//! literals pin every message field's Rust type.

use std::collections::HashMap;

use prost::Message;
use prost_types::{Struct, Timestamp};
use tonic::transport::Endpoint;
use tonic::{Request, Response, Status};

use proto::assessments::v1::{
    Assessment, CreateRequest, GetRequest, ListRequest, ListResponse, RecalculateRequest,
    ResultError, UpdateRequest,
    assessment_service_client::AssessmentServiceClient,
    assessment_service_server::{AssessmentService, AssessmentServiceServer},
};
use proto::auth::v1::{
    CreateUserRequest, Credentials, ListUsersRequest, ListUsersResponse, LogoutRequest, PublicKey,
    RefreshRequest, ResetPasswordRequest, SetActiveRequest, TokenPair, User,
    auth_service_client::AuthServiceClient,
    auth_service_server::{AuthService, AuthServiceServer},
};
use proto::calc::v1::{
    CalculateRequest, CalculateResponse, ExportRequest, ExportResponse, VariantResult,
    calc_service_client::CalcServiceClient,
    calc_service_server::{CalcService, CalcServiceServer},
};
use proto::catalog::v1::{
    FormSchema, Matrix, Snapshot, Table, Version, VersionList, VersionRef,
    catalog_service_client::CatalogServiceClient,
    catalog_service_server::{CatalogService, CatalogServiceServer},
};
use proto::downloads::v1::{
    CountByUsersRequest, CountByUsersResponse, Download, FileResponse, GetFileRequest,
    ListRequest as DownloadsListRequest, ListResponse as DownloadsListResponse, RecordRequest,
    SummaryRequest, SummaryResponse,
    download_service_client::DownloadServiceClient,
    download_service_server::{DownloadService, DownloadServiceServer},
};

type RpcResult<T> = Result<Response<T>, Status>;

/// Implements every service so the compiler checks each RPC signature.
#[derive(Clone, Copy)]
struct Stub;

fn stub<T>() -> RpcResult<T> {
    Err(Status::unimplemented("contract stub"))
}

#[tonic::async_trait]
impl AuthService for Stub {
    async fn login(&self, _: Request<Credentials>) -> RpcResult<TokenPair> {
        stub()
    }
    async fn refresh(&self, _: Request<RefreshRequest>) -> RpcResult<TokenPair> {
        stub()
    }
    async fn get_public_key(&self, _: Request<()>) -> RpcResult<PublicKey> {
        stub()
    }
    async fn logout(&self, _: Request<LogoutRequest>) -> RpcResult<()> {
        stub()
    }
    async fn create_user(&self, _: Request<CreateUserRequest>) -> RpcResult<User> {
        stub()
    }
    async fn list_users(&self, _: Request<ListUsersRequest>) -> RpcResult<ListUsersResponse> {
        stub()
    }
    async fn reset_password(&self, _: Request<ResetPasswordRequest>) -> RpcResult<()> {
        stub()
    }
    async fn set_active(&self, _: Request<SetActiveRequest>) -> RpcResult<User> {
        stub()
    }
}

#[tonic::async_trait]
impl CatalogService for Stub {
    async fn list_versions(&self, _: Request<()>) -> RpcResult<VersionList> {
        stub()
    }
    async fn get_active_version(&self, _: Request<()>) -> RpcResult<Version> {
        stub()
    }
    async fn get_form_schema(&self, _: Request<VersionRef>) -> RpcResult<FormSchema> {
        stub()
    }
    async fn get_snapshot(&self, _: Request<VersionRef>) -> RpcResult<Snapshot> {
        stub()
    }
    async fn get_matrix(&self, _: Request<()>) -> RpcResult<Matrix> {
        stub()
    }
}

#[tonic::async_trait]
impl CalcService for Stub {
    async fn calculate(&self, _: Request<CalculateRequest>) -> RpcResult<CalculateResponse> {
        stub()
    }
    async fn export(&self, _: Request<ExportRequest>) -> RpcResult<ExportResponse> {
        stub()
    }
}

#[tonic::async_trait]
impl DownloadService for Stub {
    async fn record(&self, _: Request<RecordRequest>) -> RpcResult<Download> {
        stub()
    }
    async fn list(&self, _: Request<DownloadsListRequest>) -> RpcResult<DownloadsListResponse> {
        stub()
    }
    async fn get_file(&self, _: Request<GetFileRequest>) -> RpcResult<FileResponse> {
        stub()
    }
    async fn summary(&self, _: Request<SummaryRequest>) -> RpcResult<SummaryResponse> {
        stub()
    }
    async fn count_by_users(
        &self,
        _: Request<CountByUsersRequest>,
    ) -> RpcResult<CountByUsersResponse> {
        stub()
    }
}

#[tonic::async_trait]
impl AssessmentService for Stub {
    async fn create(&self, _: Request<CreateRequest>) -> RpcResult<Assessment> {
        stub()
    }
    async fn get(&self, _: Request<GetRequest>) -> RpcResult<Assessment> {
        stub()
    }
    async fn list(&self, _: Request<ListRequest>) -> RpcResult<ListResponse> {
        stub()
    }
    async fn update(&self, _: Request<UpdateRequest>) -> RpcResult<Assessment> {
        stub()
    }
    async fn recalculate(&self, _: Request<RecalculateRequest>) -> RpcResult<Assessment> {
        stub()
    }
}

fn variant(lcc: &str) -> VariantResult {
    VariantResult {
        capex: "51653.705904963339".to_owned(),
        capex_smr: "30000.1".to_owned(),
        capex_mtr: "21653.605904963339".to_owned(),
        opex: "122904.95374188309".to_owned(),
        other_expenses: "0".to_owned(),
        other_income: "0".to_owned(),
        taxes: "0".to_owned(),
        profit_payments: "0".to_owned(),
        lcc: lcc.to_owned(),
        lcc_d: "35302.291888855281".to_owned(),
        breakdown: HashMap::from([("capex.smr".to_owned(), "30000.1".to_owned())]),
    }
}

#[tokio::test]
async fn all_services_compile_and_expose_clients() {
    let channel = Endpoint::from_static("http://127.0.0.1:1").connect_lazy();

    let _auth_client = AuthServiceClient::new(channel.clone());
    let _catalog_client = CatalogServiceClient::new(channel.clone());
    let _calc_client = CalcServiceClient::new(channel.clone());
    let _assessment_client = AssessmentServiceClient::new(channel.clone());
    let _download_client = DownloadServiceClient::new(channel);

    let _auth_server = AuthServiceServer::new(Stub);
    let _catalog_server = CatalogServiceServer::new(Stub);
    let _calc_server = CalcServiceServer::new(Stub);
    let _assessment_server = AssessmentServiceServer::new(Stub);
    let _download_server = DownloadServiceServer::new(Stub);
}

#[test]
fn calculate_response_carries_decimals_as_strings() {
    let response = CalculateResponse {
        catalog_version: 1,
        gpat: Some(variant("139266.74772926219")),
        steel: Some(variant("159421.39113308897")),
        fields: None,
    };

    let decoded = CalculateResponse::decode(response.encode_to_vec().as_slice())
        .expect("CalculateResponse must decode what it encodes");

    let gpat = decoded.gpat.expect("gpat variant is present");
    let lcc: String = gpat.lcc;
    assert_eq!(lcc, "139266.74772926219");
    let breakdown: HashMap<String, String> = gpat.breakdown;
    assert_eq!(breakdown["capex.smr"], "30000.1");
    assert_eq!(
        decoded.steel.expect("steel variant is present").lcc,
        "159421.39113308897"
    );
}

#[test]
fn contract_has_fields_in_calculate_response() {
    use prost_types::{ListValue, Value, value::Kind};
    let s = |t: &str| Value {
        kind: Some(Kind::StringValue(t.to_owned())),
    };
    let state = Struct {
        fields: [
            ("default".to_owned(), s("20")),
            (
                "effective".to_owned(),
                Value {
                    kind: Some(Kind::ListValue(ListValue {
                        values: vec![s("1"), s("2")],
                    })),
                },
            ),
        ]
        .into(),
    };
    let fields: Option<Struct> = Some(Struct {
        fields: [(
            "p37".to_owned(),
            Value {
                kind: Some(Kind::StructValue(state)),
            },
        )]
        .into(),
    });
    let response = CalculateResponse {
        fields,
        ..Default::default()
    };
    let decoded = CalculateResponse::decode(response.encode_to_vec().as_slice())
        .expect("decodes what it encodes");
    assert_eq!(decoded.fields, response.fields);
    assert!(
        decoded
            .fields
            .expect("fields present")
            .fields
            .contains_key("p37")
    );
}

#[test]
fn messages_match_contract_field_types() {
    // Catalog versions are int64; "absent" (active version) differs from 0.
    let active = VersionRef { version: None };
    let explicit_zero = VersionRef {
        version: Some(0_i64),
    };
    let decode_ref = |r: &VersionRef| {
        VersionRef::decode(r.encode_to_vec().as_slice())
            .expect("VersionRef must decode what it encodes")
            .version
    };
    assert_eq!(decode_ref(&active), None);
    assert_eq!(decode_ref(&explicit_zero), Some(0));

    let request = CalculateRequest {
        params: Some(Struct::default()),
        catalog_version: None::<i64>,
    };
    assert_eq!(request.catalog_version, None);

    let version = Version {
        id: 7_i64,
        created_at: Some(Timestamp::default()),
        source: "Excel, 06.2026".to_owned(),
        active: true,
    };
    let schema = FormSchema {
        version: version.id,
        schema: Some(Struct::default()),
    };
    let snapshot = Snapshot {
        version: version.id,
        tables: HashMap::from([(
            "rates".to_owned(),
            Table {
                rows: vec![Struct::default()],
            },
        )]),
    };
    assert_eq!(schema.version, snapshot.version);

    let tokens = TokenPair {
        access_token: String::new(),
        refresh_token: String::new(),
        access_expires_at: Some(Timestamp::default()),
    };
    let key = PublicKey {
        pem: String::new(),
        algorithm: "EdDSA".to_owned(),
    };
    assert!(tokens.access_expires_at.is_some() && !key.algorithm.is_empty());

    // Users and assessments are identified by UUID strings.
    let assessment = Assessment {
        id: "00000000-0000-0000-0000-000000000001".to_owned(),
        owner_id: "00000000-0000-0000-0000-000000000002".to_owned(),
        title: "Pipeline".to_owned(),
        number: 1_i32,
        catalog_version: version.id,
        params: Some(Struct::default()),
        passport: Some(Struct::default()),
        status: "draft".to_owned(),
        result: None::<CalculateResponse>,
        result_error: Some(ResultError {
            code: "not_calculable".to_owned(),
            message: "the result cannot be calculated for the saved inputs".to_owned(),
        }),
    };
    let listed = ListResponse {
        assessments: vec![assessment],
    };
    assert!(listed.assessments.iter().all(|a| a.result.is_none()));
    assert!(listed.assessments.iter().all(|a| a.result_error.is_some()));
}

#[test]
fn contract_has_export_rpc() {
    let request = ExportRequest {
        params: Some(Struct::default()),
        catalog_version: None::<i64>,
    };
    let decoded = ExportRequest::decode(request.encode_to_vec().as_slice())
        .expect("ExportRequest must decode what it encodes");
    assert_eq!(decoded.catalog_version, None);
    assert!(decoded.params.is_some());

    let response = ExportResponse {
        xlsx: vec![0x50, 0x4b, 0, 255],
        file_name: "lcc-2026-10-26.xlsx".to_owned(),
        catalog_version: 7_i64,
        effective_params: None,
    };
    let decoded = ExportResponse::decode(response.encode_to_vec().as_slice())
        .expect("ExportResponse must decode what it encodes");
    assert_eq!(decoded, response);
}
