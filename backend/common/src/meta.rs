//! gRPC metadata keys shared between services.

/// Request correlation id.
pub const REQUEST_ID: &str = "x-request-id";
/// Client IP as seen by the gateway (login throttling).
pub const CLIENT_IP: &str = "x-client-ip";
/// Seconds to wait, set on a `ResourceExhausted` status.
pub const RETRY_AFTER: &str = "retry-after";
/// Authenticated user id, set by the gateway.
pub const USER_ID: &str = "x-user-id";
