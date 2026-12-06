//! Types used by several domains. Types only, no domain behaviour.

/// Why something Encore asked of Spotify or of the system did not happen.
///
/// The one closed set of failures that crosses the seam between `core` and its adapters.
/// Adapters map library errors into it; each domain maps the variants it can receive
/// to what the user is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    AccessDenied,
    ClientRejected,
    AddressInUse,
    Unreachable,
    SessionEnded,
    PremiumRequired,
    DeviceUnavailable,
    RateLimited { retry_after: std::time::Duration },
    Other,
}
