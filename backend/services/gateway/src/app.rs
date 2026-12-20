//! Router assembly.

use std::{sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    middleware,
    routing::get,
};
use proto::{
    assessments::v1::assessment_service_client::AssessmentServiceClient,
    auth::v1::auth_service_client::AuthServiceClient,
    calc::v1::calc_service_client::CalcServiceClient,
    catalog::v1::catalog_service_client::CatalogServiceClient,
    downloads::v1::download_service_client::DownloadServiceClient,
};
use tonic::transport::Channel;
use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};
use utoipa_axum::router::OpenApiRouter;
use utoipa_scalar::{Scalar, Servable};

pub use crate::auth::Keys;
use crate::{
    errors::ApiError,
    extract::BODY_LIMIT,
    request_id, routes,
    sessions::{CookieCfg, SessionCheck},
};

/// Deadline for every upstream gRPC call.
pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(15);

/// gRPC message limit towards `downloads`: a 16 MiB workbook plus headroom (as in the service).
const DOWNLOADS_MAX_MESSAGE: usize = proto::MAX_DOWNLOADS_MESSAGE_BYTES;

/// Base URLs of the internal services (e.g. `http://auth:50051`).
pub struct Urls<'a> {
    pub auth: &'a str,
    pub catalog: &'a str,
    pub calc: &'a str,
    pub assessments: &'a str,
    pub downloads: &'a str,
}

/// gRPC clients of the five internal services.
#[derive(Clone)]
pub struct Clients {
    pub auth: AuthServiceClient<Channel>,
    pub catalog: CatalogServiceClient<Channel>,
    pub calc: CalcServiceClient<Channel>,
    pub assessments: AssessmentServiceClient<Channel>,
    pub downloads: DownloadServiceClient<Channel>,
}

impl Clients {
    /// Lazy connections to the given base URLs.
    ///
    /// # Errors
    /// Returns an error if a URL is not a valid URI.
    pub fn connect_lazy(urls: &Urls<'_>) -> Result<Self, tonic::codegen::http::uri::InvalidUri> {
        let ch = |url: &str| Channel::from_shared(url.to_owned()).map(|e| e.connect_lazy());
        Ok(Self {
            auth: AuthServiceClient::new(ch(urls.auth)?),
            catalog: CatalogServiceClient::new(ch(urls.catalog)?),
            calc: CalcServiceClient::new(ch(urls.calc)?),
            assessments: AssessmentServiceClient::new(ch(urls.assessments)?),
            downloads: DownloadServiceClient::new(ch(urls.downloads)?)
                .max_decoding_message_size(DOWNLOADS_MAX_MESSAGE)
                .max_encoding_message_size(DOWNLOADS_MAX_MESSAGE),
        })
    }
}

/// Shared handler state.
#[derive(Clone)]
pub struct AppState {
    pub clients: Clients,
    pub keys: Keys,
    pub sessions: Arc<dyn SessionCheck>,
    pub cookie: CookieCfg,
    pub forms: crate::form_cache::FormCache,
}

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer_auth",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            ),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "LCC calculator API",
        description = "HTTP/JSON gateway for the life-cycle cost calculator."
    ),
    tags(
        (name = "auth", description = "Login, token refresh and logout"),
        (name = "admin", description = "User management (admin role only)"),
        (name = "downloads", description = "Export journal and stored files (admin role only)"),
        (name = "catalog", description = "Catalog versions and the form schema"),
        (name = "calc", description = "Stateless calculation"),
        (name = "export", description = "Excel workbook export"),
        (name = "assessments", description = "Saved assessments")
    ),
    components(schemas(crate::errors::ErrorBody)),
    modifiers(&SecurityAddon)
)]
struct ApiDoc;

async fn ready(State(keys): State<Keys>) -> StatusCode {
    if keys.is_loaded() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn fallback() -> ApiError {
    ApiError::not_found("no such route")
}

/// Builds the HTTP router and its `OpenAPI` document.
///
/// Fully injectable: tests pass clients connected to in-process fake servers
/// and a [`Keys`] holder with a known key.
pub fn build(
    clients: Clients,
    keys: Keys,
    sessions: Arc<dyn SessionCheck>,
    cookie: CookieCfg,
) -> (Router, utoipa::openapi::OpenApi) {
    let state = AppState {
        clients,
        keys: keys.clone(),
        sessions,
        cookie,
        forms: crate::form_cache::FormCache::default(),
    };
    let api = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest("/api/v1/admin", routes::admin::router())
        .nest("/api/v1/auth", routes::auth::router())
        .nest("/api/v1/catalog", routes::catalog::router())
        .nest("/api/v1/calc", routes::calc::router())
        .nest("/api/v1/export", routes::export::router())
        .nest("/api/v1/assessments", routes::assessments::router())
        .with_state(state);
    let (router, openapi) = api.split_for_parts();

    let spec = openapi.clone();
    let router = router
        .route("/openapi.json", get(move || async move { Json(spec) }))
        .merge(Scalar::with_url("/docs", openapi.clone()))
        .route("/health", get(|| async { StatusCode::OK }))
        .route("/ready", get(ready).with_state(keys))
        .fallback(fallback)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn(request_id::layer));
    (router, openapi)
}
