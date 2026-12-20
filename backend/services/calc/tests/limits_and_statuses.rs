//! Message size limits and the mapping of catalog statuses.

use calc::{connect::MAX_MESSAGE_SIZE, error::CalcError, service::MAX_REQUEST_SIZE};
use tonic::{Code, Status};

#[test]
fn request_and_snapshot_limits_have_their_documented_sizes() {
    assert_eq!(MAX_REQUEST_SIZE, 4_194_304, "4 MiB for requests");
    assert_eq!(MAX_MESSAGE_SIZE, 268_435_456, "256 MiB for snapshots");
}

#[test]
fn catalog_precondition_failure_keeps_its_code_and_text() {
    let status = Status::from(CalcError::Catalog(Status::failed_precondition(
        "no active catalog version",
    )));
    assert_eq!(status.code(), Code::FailedPrecondition);
    assert_eq!(status.message(), "no active catalog version");
}
