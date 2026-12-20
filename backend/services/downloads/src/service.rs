//! gRPC `DownloadService` implementation.

use common::{
    grpc::to_timestamp,
    paging::{Page, Search, like_pattern},
};
use proto::downloads::v1::{
    CountByUsersRequest, CountByUsersResponse, DayCount, Download, FileResponse, GetFileRequest,
    ListRequest, ListResponse, RecordRequest, SummaryRequest, SummaryResponse,
    UserCount as UserCountDto, download_service_server::DownloadService,
};
use std::{collections::HashSet, sync::Arc, time::Duration};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use serde_json::Value;
use tonic::{Request, Response, Status};
use uuid::Uuid;

use crate::{
    error::DownloadError,
    purge::PurgeTask,
    stats::UserCount,
    store::{Filter, NewDownload, Row, Store},
};

/// Largest stored file.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
/// gRPC message limit: the largest file plus headroom for the other fields.
pub const MAX_MESSAGE_BYTES: usize = proto::MAX_DOWNLOADS_MESSAGE_BYTES;
/// Most users in one `CountByUsers`.
const MAX_COUNT_IDS: usize = 10;
/// Concurrent `Record` and `GetFile` calls: 16 MiB x ~3 copies per request, container
/// `mem_limit` 1 GB.
const FILE_CONCURRENCY: usize = 4;

/// gRPC front of the [`Store`].
#[derive(Debug, Clone)]
pub struct DownloadsGrpc {
    store: Store,
    retention_days: i64,
    file_slots: Arc<Semaphore>,
    // Held only so the purge loop dies with the last clone of the service.
    purge: Option<Arc<PurgeTask>>,
}

impl DownloadsGrpc {
    #[must_use]
    pub fn new(store: Store, retention_days: i64) -> Self {
        Self {
            store,
            retention_days,
            file_slots: Arc::new(Semaphore::new(FILE_CONCURRENCY)),
            purge: None,
        }
    }

    /// The permits behind the `Record`/`GetFile` limit (for tests that hold them).
    #[must_use]
    pub fn file_slots(&self) -> Arc<Semaphore> {
        Arc::clone(&self.file_slots)
    }

    async fn file_slot(&self) -> Result<OwnedSemaphorePermit, Status> {
        (Arc::clone(&self.file_slots).acquire_owned().await)
            .map_err(|_| Status::unavailable("shutting down"))
    }

    /// Also removes expired files right away and then every `every`.
    #[must_use]
    pub fn with_purge(mut self, every: Duration) -> Self {
        self.purge = Some(Arc::new(PurgeTask::spawn(self.store.clone(), every)));
        self
    }
}

fn parse_uuid(raw: &str, what: &'static str) -> Result<Uuid, DownloadError> {
    Uuid::parse_str(raw).map_err(|_| DownloadError::InvalidArgument(what))
}

fn to_download(row: Row) -> Download {
    Download {
        id: row.id.to_string(),
        user_id: row.user_id.to_string(),
        user_email: row.user_email,
        created_at: Some(to_timestamp(row.created_at)),
        catalog_version: row.catalog_version,
        params_json: row.params.to_string(),
        file_name: row.file_name,
        size_bytes: row.size_bytes,
        file_expires_at: Some(to_timestamp(row.file_expires_at)),
        file_available: row.file_available,
    }
}

fn check_record(r: &RecordRequest) -> Result<(Uuid, Value), DownloadError> {
    let user_id = parse_uuid(&r.user_id, "user_id is not a valid UUID")?;
    if r.user_email.is_empty() || r.file_name.is_empty() || r.catalog_version < 1 {
        return Err(DownloadError::InvalidArgument(
            "user_email, catalog_version and file_name are required",
        ));
    }
    if r.file.is_empty() || r.file.len() > MAX_FILE_BYTES {
        return Err(DownloadError::InvalidArgument(
            "file must be 1 byte to 16 MiB",
        ));
    }
    if r.params_json.len() > proto::MAX_JOURNAL_PARAMS_BYTES {
        return Err(DownloadError::InvalidArgument(
            "params_json exceeds size limit",
        ));
    }
    let params = serde_json::from_str(&r.params_json)
        .map_err(|_| DownloadError::InvalidArgument("params_json is not valid JSON"))?;
    Ok((user_id, params))
}

fn check_list(r: &ListRequest) -> Result<(Option<Uuid>, String, Page), DownloadError> {
    let user_id = if r.user_id.is_empty() {
        None
    } else {
        Some(parse_uuid(&r.user_id, "user_id is not a valid UUID")?)
    };
    let search = Search::parse(&r.query)?;
    let page = Page::parse(r.limit, r.offset)?;
    Ok((user_id, like_pattern(search.as_ref()), page))
}

fn to_user_count(c: UserCount) -> UserCountDto {
    UserCountDto {
        user_id: c.user_id.to_string(),
        user_email: c.user_email,
        count: c.count,
    }
}

fn check_ids(raw: &[String]) -> Result<Vec<Uuid>, DownloadError> {
    if raw.len() > MAX_COUNT_IDS {
        return Err(DownloadError::InvalidArgument("at most 10 user_ids"));
    }
    let ids = raw
        .iter()
        .map(|s| parse_uuid(s, "user_ids must be UUIDs"))
        .collect::<Result<HashSet<_>, _>>()?;
    Ok(ids.into_iter().collect())
}

#[tonic::async_trait]
impl DownloadService for DownloadsGrpc {
    async fn record(&self, request: Request<RecordRequest>) -> Result<Response<Download>, Status> {
        let _slot = self.file_slot().await?;
        let r = request.into_inner();
        let (user_id, params) = check_record(&r)?;
        let new = NewDownload {
            user_id,
            user_email: &r.user_email,
            catalog_version: r.catalog_version,
            params: &params,
            file_name: &r.file_name,
            file: &r.file,
        };
        let row = self.store.record(new, self.retention_days).await?;
        Ok(Response::new(to_download(row)))
    }

    async fn list(&self, request: Request<ListRequest>) -> Result<Response<ListResponse>, Status> {
        let r = request.into_inner();
        let (user_id, like, page) = check_list(&r)?;
        let filter = Filter {
            user_id,
            like: &like,
        };
        let (rows, total) = self
            .store
            .list(filter, (page.limit(), page.offset()))
            .await?;
        Ok(Response::new(ListResponse {
            items: rows.into_iter().map(to_download).collect(),
            total,
        }))
    }

    async fn get_file(
        &self,
        request: Request<GetFileRequest>,
    ) -> Result<Response<FileResponse>, Status> {
        let _slot = self.file_slot().await?;
        let id = parse_uuid(&request.into_inner().id, "id is not a valid UUID")?;
        let (file_name, data) = self.store.file(id).await?;
        Ok(Response::new(FileResponse { file_name, data }))
    }

    async fn summary(
        &self,
        _: Request<SummaryRequest>,
    ) -> Result<Response<SummaryResponse>, Status> {
        let s = self.store.summary().await?;
        Ok(Response::new(SummaryResponse {
            total_downloads: s.total_downloads,
            active_users: s.active_users,
            stored_bytes: s.stored_bytes,
            per_day: (s.per_day.into_iter())
                .map(|(day, count)| DayCount {
                    date: day.to_string(),
                    count,
                })
                .collect(),
            top_users: s.top_users.into_iter().map(to_user_count).collect(),
            retention_days: i32::try_from(self.retention_days).unwrap_or(i32::MAX),
        }))
    }

    async fn count_by_users(
        &self,
        request: Request<CountByUsersRequest>,
    ) -> Result<Response<CountByUsersResponse>, Status> {
        let ids = check_ids(&request.into_inner().user_ids)?;
        let found = self.store.count_by_users(&ids).await?;
        let counts = (ids.iter())
            .map(|id| {
                found
                    .iter()
                    .find(|c| c.user_id == *id)
                    .cloned()
                    .unwrap_or(UserCount {
                        user_id: *id,
                        user_email: String::new(),
                        count: 0,
                    })
            })
            .map(to_user_count)
            .collect();
        Ok(Response::new(CountByUsersResponse { counts }))
    }
}
