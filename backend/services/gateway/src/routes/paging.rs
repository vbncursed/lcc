//! Page and search parsing of the admin lists: the shared `common::paging` rules as HTTP 400.

use common::paging::{MAX_PAGE, Page, PagingError, Search};

use crate::errors::ApiError;

impl From<PagingError> for ApiError {
    fn from(e: PagingError) -> Self {
        Self::invalid_field(e.field(), e.to_string())
    }
}

/// `limit` defaults to the largest page; `offset` to 0.
pub(super) fn page(limit: Option<i64>, offset: Option<i64>) -> Result<Page, ApiError> {
    Ok(Page::parse(limit.unwrap_or(MAX_PAGE), offset.unwrap_or(0))?)
}

/// The trimmed search text; empty means no search.
pub(super) fn search(query: Option<&str>) -> Result<String, ApiError> {
    let search = Search::parse(query.unwrap_or_default())?;
    Ok(search.map_or_default(|s| s.as_str().to_owned()))
}
