//! Admin DTOs of the export journal.

use proto::downloads::v1::{DayCount, Download, SummaryResponse, UserCount};
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

use super::{UserDto, rfc3339};
use crate::errors::ApiError;

/// One page of users.
#[derive(Debug, Serialize, ToSchema)]
pub struct UsersPageDto {
    pub items: Vec<UserDto>,
    /// Users matching the filter, regardless of the page.
    pub total: i64,
}

/// One journal entry.
#[derive(Debug, Serialize, ToSchema)]
pub struct DownloadDto {
    pub id: String,
    pub user_id: String,
    /// Email at export time.
    pub user_email: String,
    /// RFC 3339, UTC.
    pub created_at: String,
    pub catalog_version: i64,
    /// Form values of the calculation.
    #[schema(value_type = Object)]
    pub params: Value,
    pub file_name: String,
    pub size_bytes: i64,
    /// RFC 3339, UTC.
    pub file_expires_at: String,
    /// The file is still stored and not expired.
    pub file_available: bool,
}

impl TryFrom<Download> for DownloadDto {
    type Error = ApiError;

    /// The journal column is `jsonb`, so unreadable `params_json` means a broken service: 500.
    fn try_from(d: Download) -> Result<Self, ApiError> {
        let params = serde_json::from_str(&d.params_json)
            .map_err(|e| ApiError::internal(&format!("download {}: params_json: {e}", d.id)))?;
        Ok(Self {
            id: d.id,
            user_id: d.user_id,
            user_email: d.user_email,
            created_at: d.created_at.as_ref().map_or_default(rfc3339),
            catalog_version: d.catalog_version,
            params,
            file_name: d.file_name,
            size_bytes: d.size_bytes,
            file_expires_at: d.file_expires_at.as_ref().map_or_default(rfc3339),
            file_available: d.file_available,
        })
    }
}

/// One page of the journal.
#[derive(Debug, Serialize, ToSchema)]
pub struct DownloadsPageDto {
    pub items: Vec<DownloadDto>,
    /// Rows matching the filter, regardless of the page.
    pub total: i64,
}

/// Exports on one day.
#[derive(Debug, Serialize, ToSchema)]
pub struct DayCountDto {
    /// `YYYY-MM-DD`, UTC.
    pub date: String,
    pub count: i64,
}

/// A user and their export count.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserCountDto {
    pub user_id: String,
    pub user_email: String,
    pub count: i64,
}

/// Totals for the dashboard.
#[derive(Debug, Serialize, ToSchema)]
pub struct SummaryDto {
    pub total_downloads: i64,
    /// Users with at least one export.
    pub active_users: i64,
    /// Bytes of files still stored.
    pub stored_bytes: i64,
    /// Last 30 days, oldest first.
    pub per_day: Vec<DayCountDto>,
    /// Up to 10 users, most exports first.
    pub top_users: Vec<UserCountDto>,
    /// Days a stored file lives before it is purged.
    pub retention_days: i32,
}

impl From<DayCount> for DayCountDto {
    fn from(d: DayCount) -> Self {
        Self {
            date: d.date,
            count: d.count,
        }
    }
}

impl From<UserCount> for UserCountDto {
    fn from(u: UserCount) -> Self {
        Self {
            user_id: u.user_id,
            user_email: u.user_email,
            count: u.count,
        }
    }
}

impl From<SummaryResponse> for SummaryDto {
    fn from(s: SummaryResponse) -> Self {
        Self {
            total_downloads: s.total_downloads,
            active_users: s.active_users,
            stored_bytes: s.stored_bytes,
            per_day: s.per_day.into_iter().map(Into::into).collect(),
            top_users: s.top_users.into_iter().map(Into::into).collect(),
            retention_days: s.retention_days,
        }
    }
}
