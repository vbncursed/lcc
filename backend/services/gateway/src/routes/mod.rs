//! HTTP routes, one module per domain.

use std::sync::Arc;

use proto::catalog::v1::VersionRef;

use crate::{
    app::AppState,
    auth::{Authed, Role},
    convert::to_struct,
    dto::CalcBody,
    errors::ApiError,
    validate::FormRules,
};

pub mod admin;
pub mod admin_downloads;
pub mod assessments;
pub mod auth;
pub mod calc;
pub mod catalog;
pub mod export;
mod paging;

/// Id of the active catalog version.
async fn active_version(state: &AppState, who: &Authed) -> Result<i64, ApiError> {
    Ok(state
        .clients
        .catalog
        .clone()
        .get_active_version(who.request(()))
        .await?
        .into_inner()
        .id)
}

/// Form rules of `version` (`None` = active). The schema is fetched and parsed
/// once per version; the active id is resolved on every call, so a newly
/// activated version is picked up at once.
pub(crate) async fn form_rules(
    state: &AppState,
    who: &Authed,
    version: Option<i64>,
) -> Result<Arc<FormRules>, ApiError> {
    let id = match version {
        Some(v) => v,
        None => active_version(state, who).await?,
    };
    if let Some(rules) = state.forms.get(id) {
        return Ok(rules);
    }
    let schema = state
        .clients
        .catalog
        .clone()
        .get_form_schema(who.request(VersionRef { version: Some(id) }))
        .await?
        .into_inner();
    let rules = Arc::new(
        FormRules::from_schema(
            schema
                .schema
                .as_ref()
                .unwrap_or(&prost_types::Struct::default()),
        )
        .map_err(|e| ApiError::schema_unusable(schema.version, &e.to_string()))?,
    );
    state.forms.put(id, rules.clone());
    Ok(rules)
}

/// The version a `/calc` or `/export` caller may use: users only the active
/// one (a stray version would thrash calc's two-model cache), admins any
/// retained one.
async fn selectable_version(
    state: &AppState,
    who: &Authed,
    requested: Option<i64>,
) -> Result<Option<i64>, ApiError> {
    match requested {
        Some(v) if who.role != Role::Admin && v != active_version(state, who).await? => {
            Err(ApiError::not_found("catalog version is not available"))
        }
        other => Ok(other),
    }
}

/// The `params` of a `/calc` or `/export` body, validated and normalised
/// against the form of the version it names.
pub(crate) async fn calc_params(
    state: &AppState,
    who: &Authed,
    body: &CalcBody,
) -> Result<prost_types::Struct, ApiError> {
    let version = selectable_version(state, who, body.catalog_version).await?;
    let rules = form_rules(state, who, version).await?;
    Ok(to_struct(&rules.normalize(&body.params)?))
}
