//! gRPC `AssessmentService` implementation.
//!
//! `Get` always returns the latest number: the proto request carries only an
//! id, so a specific number cannot be requested.

mod params;

use common::grpc::with_request_id;
use common::meta::{REQUEST_ID, USER_ID};
use params::normalize_saved_params;
use prost_types::Struct;
use proto::{
    assessments::v1::{
        Assessment, CreateRequest, GetRequest, ListRequest, ListResponse, RecalculateRequest,
        ResultError, UpdateRequest, assessment_service_server::AssessmentService,
    },
    calc::v1::{CalculateRequest, calc_service_client::CalcServiceClient},
    catalog::v1::catalog_service_client::CatalogServiceClient,
};
use serde_json::Value;
use tonic::{Code, Request, Response, Status, codegen::http::uri::InvalidUri, transport::Channel};
use uuid::Uuid;

use crate::{
    error::AssessmentError,
    store::{self, Fields, Row, Store, Update},
};

/// Maximum serialized size of `params` / `passport`.
pub const MAX_JSON_BYTES: usize = 256 * 1024;
/// Maximum title length in characters.
pub const MAX_TITLE_CHARS: usize = 200;
/// Maximum status length in characters.
pub const MAX_STATUS_CHARS: usize = 64;
/// Status given to new assessments.
pub const INITIAL_STATUS: &str = "draft";

/// gRPC front of the [`Store`] with lazily connected upstream clients.
#[derive(Debug, Clone)]
pub struct AssessmentsGrpc {
    store: Store,
    calc: CalcServiceClient<Channel>,
    catalog: CatalogServiceClient<Channel>,
}

/// What calc made of the saved inputs: a result or a stable error code.
type CalcOutcome = Result<proto::calc::v1::CalculateResponse, &'static str>;

fn attach_outcome(assessment: &mut Assessment, outcome: CalcOutcome) {
    match outcome {
        Ok(result) => assessment.result = Some(result),
        Err(code) => {
            assessment.result_error = Some(ResultError {
                code: code.to_owned(),
                message: RESULT_ERROR_MESSAGE.to_owned(),
            });
        }
    }
}

impl AssessmentsGrpc {
    /// Asks calc to evaluate the saved inputs; a code the saved inputs can
    /// cause is an outcome, anything else is an upstream failure.
    async fn calc_outcome(
        &self,
        row: &Row,
        request_id: Option<&str>,
    ) -> Result<CalcOutcome, Status> {
        let calc_request = with_request_id(
            CalculateRequest {
                params: Some(json_to_struct(&row.params)?),
                catalog_version: Some(row.catalog_version),
            },
            request_id,
        );
        let status = match self.calc.clone().calculate(calc_request).await {
            Ok(response) => return Ok(Ok(response.into_inner())),
            Err(status) => status,
        };
        let Some(code) = result_error(status.code()) else {
            return Err(AssessmentError::Upstream(status).into());
        };
        tracing::warn!(
            assessment_id = %row.id,
            request_id = request_id.unwrap_or("-"),
            calc_code = ?status.code(),
            calc_message = status.message(),
            "calc cannot evaluate the saved inputs"
        );
        Ok(Err(code))
    }

    /// Builds the service; upstream channels connect on first use.
    ///
    /// # Errors
    /// Fails when a URL is not a valid URI.
    pub fn connect(store: Store, calc_url: &str, catalog_url: &str) -> Result<Self, InvalidUri> {
        Ok(Self {
            store,
            calc: CalcServiceClient::new(Channel::from_shared(calc_url.to_owned())?.connect_lazy()),
            catalog: CatalogServiceClient::new(
                Channel::from_shared(catalog_url.to_owned())?.connect_lazy(),
            ),
        })
    }

    async fn active_version(&self, request_id: Option<&str>) -> Result<i64, AssessmentError> {
        let version = self
            .catalog
            .clone()
            .get_active_version(with_request_id((), request_id))
            .await
            .map_err(AssessmentError::Upstream)?;
        Ok(version.into_inner().id)
    }
}

#[tonic::async_trait]
impl AssessmentService for AssessmentsGrpc {
    async fn create(
        &self,
        request: Request<CreateRequest>,
    ) -> Result<Response<Assessment>, Status> {
        let owner = caller(&request)?;
        let request_id = request_id(&request);
        let msg = request.into_inner();
        let fields = fields(
            &msg.title,
            msg.params,
            msg.passport,
            INITIAL_STATUS.to_owned(),
        )?;
        let version = self.active_version(request_id.as_deref()).await?;
        let row = self.store.create(owner, version, &fields).await?;
        Ok(Response::new(to_assessment(row, None)?))
    }

    async fn get(&self, request: Request<GetRequest>) -> Result<Response<Assessment>, Status> {
        let owner = caller(&request)?;
        let request_id = request_id(&request);
        let msg = request.into_inner();
        let id = parse_id(&msg.id)?;
        let row = self.store.get_latest(owner, id).await?;
        if msg.skip_result {
            return Ok(Response::new(to_assessment(row, None)?));
        }
        let outcome = self.calc_outcome(&row, request_id.as_deref()).await?;
        let mut assessment = to_assessment(row, None)?;
        attach_outcome(&mut assessment, outcome);
        Ok(Response::new(assessment))
    }

    async fn list(&self, request: Request<ListRequest>) -> Result<Response<ListResponse>, Status> {
        let owner = caller(&request)?;
        let msg = request.into_inner();
        let (limit, offset) = page(msg.limit, msg.offset)?;
        let rows = self.store.list(owner, limit, offset).await?;
        let assessments = rows
            .into_iter()
            .map(|row| to_assessment(row, None))
            .collect::<Result<_, _>>()?;
        Ok(Response::new(ListResponse { assessments }))
    }

    async fn update(
        &self,
        request: Request<UpdateRequest>,
    ) -> Result<Response<Assessment>, Status> {
        let owner = caller(&request)?;
        let msg = request.into_inner();
        let id = parse_id(&msg.id)?;
        if msg.status.is_empty() {
            return Err(
                AssessmentError::InvalidArgument("status must not be empty".to_owned()).into(),
            );
        }
        let fields = fields(&msg.title, msg.params, msg.passport, msg.status)?;
        let row = self
            .store
            .update(&Update {
                owner,
                id,
                fields: &fields,
                expected_version: msg.expected_catalog_version,
            })
            .await?;
        Ok(Response::new(to_assessment(row, None)?))
    }

    async fn recalculate(
        &self,
        request: Request<RecalculateRequest>,
    ) -> Result<Response<Assessment>, Status> {
        let owner = caller(&request)?;
        let request_id = request_id(&request);
        let id = parse_id(&request.into_inner().id)?;
        // Ownership is verified first so foreign ids never reach the catalog.
        self.store.get_latest(owner, id).await?;
        let version = self.active_version(request_id.as_deref()).await?;
        let row = self.store.recalculate(owner, id, version).await?;
        Ok(Response::new(to_assessment(row, None)?))
    }
}

/// Fixed, generic text: the calc status message may name a field or cell.
const RESULT_ERROR_MESSAGE: &str = "the result cannot be calculated for the saved inputs";

/// Calc codes that describe the saved inputs (not the infrastructure) and
/// are folded into `Assessment.result_error`.
fn result_error(code: Code) -> Option<&'static str> {
    match code {
        Code::FailedPrecondition => Some("not_calculable"),
        Code::InvalidArgument => Some("invalid_inputs"),
        _ => None,
    }
}

/// Caller identity from `x-user-id` metadata only.
fn caller<T>(request: &Request<T>) -> Result<Uuid, AssessmentError> {
    request
        .metadata()
        .get(USER_ID)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| Uuid::parse_str(v).ok())
        .ok_or(AssessmentError::Unauthenticated)
}

fn request_id<T>(request: &Request<T>) -> Option<String> {
    request
        .metadata()
        .get(REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn parse_id(id: &str) -> Result<Uuid, AssessmentError> {
    Uuid::parse_str(id)
        .map_err(|_| AssessmentError::InvalidArgument("id must be a UUID".to_owned()))
}

/// Validates and converts editable request fields.
fn fields(
    title: &str,
    params: Option<Struct>,
    passport: Option<Struct>,
    status: String,
) -> Result<Fields, AssessmentError> {
    let too_long = |what: &str, max: usize| {
        AssessmentError::InvalidArgument(format!("{what} must be at most {max} characters"))
    };
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(too_long("title", MAX_TITLE_CHARS));
    }
    if status.chars().count() > MAX_STATUS_CHARS {
        return Err(too_long("status", MAX_STATUS_CHARS));
    }
    Ok(Fields {
        title: title.to_owned(),
        params: bounded_json("params", params)?,
        passport: bounded_json("passport", passport)?,
        status,
    })
}

fn bounded_json(what: &str, value: Option<Struct>) -> Result<Value, AssessmentError> {
    let json = struct_to_json(&value.unwrap_or_default(), what)?;
    if json.to_string().len() > MAX_JSON_BYTES {
        return Err(AssessmentError::InvalidArgument(format!(
            "{what} must be at most {MAX_JSON_BYTES} bytes of JSON"
        )));
    }
    Ok(json)
}

fn to_assessment(
    row: Row,
    result: Option<proto::calc::v1::CalculateResponse>,
) -> Result<Assessment, AssessmentError> {
    let mut params = row.params;
    normalize_saved_params(&mut params);
    Ok(Assessment {
        id: row.id.to_string(),
        owner_id: row.owner_id.to_string(),
        title: row.title,
        number: row.number,
        catalog_version: row.catalog_version,
        params: Some(json_to_struct(&params)?),
        passport: Some(json_to_struct(&row.passport)?),
        status: row.status,
        result,
        result_error: None,
    })
}

/// Validated `(limit, offset)` of a list request; limit 0 means the default page.
fn page(limit: i32, offset: i32) -> Result<(i64, i64), AssessmentError> {
    let limit = match i64::from(limit) {
        0 => store::DEFAULT_PAGE,
        l @ 1..=store::MAX_PAGE => l,
        _ => {
            return Err(AssessmentError::InvalidArgument(format!(
                "limit must be between 1 and {}",
                store::MAX_PAGE
            )));
        }
    };
    if offset < 0 {
        return Err(AssessmentError::InvalidArgument(
            "offset must not be negative".to_owned(),
        ));
    }
    Ok((limit, i64::from(offset)))
}

fn struct_to_json(s: &Struct, what: &str) -> Result<Value, AssessmentError> {
    proto::structs::from_struct(s)
        .map_err(|e| AssessmentError::InvalidArgument(format!("{what} contains a {e}")))
}

fn json_to_struct(value: &Value) -> Result<Struct, AssessmentError> {
    match value {
        Value::Object(map) => Ok(proto::structs::to_struct(map)),
        _ => Err(AssessmentError::InvalidData("expected a JSON object")),
    }
}

#[cfg(test)]
mod struct_tests {
    use prost_types::{Value as PbValue, value::Kind};
    use serde_json::json;

    use super::*;

    #[test]
    fn nested_values_round_trip_and_non_finite_is_an_error() {
        let v = json!({"a": [1.5, "x", true, null, {"b": 2}]});
        let s = json_to_struct(&v).unwrap_or_default();
        assert_eq!(struct_to_json(&s, "p").ok(), Some(v));
        let bad = Struct {
            fields: [(
                "n".to_owned(),
                PbValue {
                    kind: Some(Kind::NumberValue(f64::NAN)),
                },
            )]
            .into(),
        };
        assert!(struct_to_json(&bad, "p").is_err());
    }
}
