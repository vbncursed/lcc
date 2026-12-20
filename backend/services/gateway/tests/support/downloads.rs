//! Fake `downloads` service: records `Record` calls, can answer `UNAVAILABLE`.

use std::sync::{Arc, Mutex, atomic::AtomicBool};

use proto::downloads::v1::{
    CountByUsersRequest, CountByUsersResponse, Download, FileResponse, GetFileRequest, ListRequest,
    ListResponse, RecordRequest, SummaryRequest, SummaryResponse, UserCount,
    download_service_server::DownloadService,
};
use tonic::{Request as TReq, Response, Status};

use super::{Fakes, Seen, seen};

#[derive(Default)]
pub struct DownloadsFake {
    /// Every `Record` request received, in order.
    pub recorded: Mutex<Vec<Seen<RecordRequest>>>,
    /// Makes every call answer `UNAVAILABLE`.
    pub down: AtomicBool,
    /// The journal `List` filters (by user id and email substring) and pages.
    pub items: Mutex<Vec<Download>>,
    /// Reply of `Summary`.
    pub summary: Mutex<SummaryResponse>,
    /// Counts `CountByUsers` knows; users not listed here get 0.
    pub counts: Mutex<Vec<UserCount>>,
    /// Ids the last `CountByUsers` asked for.
    pub counted: Mutex<Vec<String>>,
    /// Reply of `GetFile`; `NOT_FOUND` when unset.
    pub file: Mutex<Option<FileResponse>>,
    /// Makes `GetFile` fail with this status (wins over `file`).
    pub file_error: Mutex<Option<Status>>,
}

pub struct FakeDownloads(pub Arc<Fakes>);

impl FakeDownloads {
    fn check(&self) -> Result<(), Status> {
        if self
            .0
            .downloads
            .down
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(Status::unavailable("downloads is down"));
        }
        Ok(())
    }
}

#[tonic::async_trait]
impl DownloadService for FakeDownloads {
    async fn record(&self, r: TReq<RecordRequest>) -> Result<Response<Download>, Status> {
        self.check()?;
        self.0.downloads.recorded.lock().unwrap().push(seen(r));
        Ok(Response::new(Download::default()))
    }

    async fn list(&self, r: TReq<ListRequest>) -> Result<Response<ListResponse>, Status> {
        self.check()?;
        let m = r.into_inner();
        let hits: Vec<Download> = self
            .0
            .downloads
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|d| {
                (m.user_id.is_empty() || d.user_id == m.user_id) && d.user_email.contains(&m.query)
            })
            .cloned()
            .collect();
        let total = i64::try_from(hits.len()).unwrap();
        let items = hits
            .into_iter()
            .skip(usize::try_from(m.offset).unwrap())
            .take(usize::try_from(m.limit).unwrap())
            .collect();
        Ok(Response::new(ListResponse { items, total }))
    }

    async fn get_file(&self, _: TReq<GetFileRequest>) -> Result<Response<FileResponse>, Status> {
        self.check()?;
        let d = &self.0.downloads;
        if let Some(e) = d.file_error.lock().unwrap().clone() {
            return Err(e);
        }
        let file = d.file.lock().unwrap().clone();
        file.map(Response::new)
            .ok_or_else(|| Status::not_found("no such download"))
    }

    async fn summary(&self, _: TReq<SummaryRequest>) -> Result<Response<SummaryResponse>, Status> {
        self.check()?;
        Ok(Response::new(
            self.0.downloads.summary.lock().unwrap().clone(),
        ))
    }

    async fn count_by_users(
        &self,
        r: TReq<CountByUsersRequest>,
    ) -> Result<Response<CountByUsersResponse>, Status> {
        self.check()?;
        let ids = r.into_inner().user_ids;
        let known = self.0.downloads.counts.lock().unwrap().clone();
        let counts = ids
            .iter()
            .map(|id| {
                known
                    .iter()
                    .find(|c| &c.user_id == id)
                    .cloned()
                    .unwrap_or(UserCount {
                        user_id: id.clone(),
                        ..UserCount::default()
                    })
            })
            .collect();
        *self.0.downloads.counted.lock().unwrap() = ids;
        Ok(Response::new(CountByUsersResponse { counts }))
    }
}
