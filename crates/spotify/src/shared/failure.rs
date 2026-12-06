//! Translation of Spotify failures into the shared error enum.
//!
//! [`Extracted::from_client_error`] reads the few values that matter out of `rspotify`'s
//! error; the translations from [`Failure`] are pure.

use std::time::Duration;

use encore_core::shared::Error;
use rspotify::ClientError;
use rspotify::http::HttpError;
use serde::Deserialize;

/// How long to wait after a 429 whose `Retry-After` is missing or not a number of seconds.
pub(crate) const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(5);

/// A request to Spotify that did not succeed, reduced to plain values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure<'a> {
    /// Spotify answered with an unsuccessful status.
    Status {
        status: u16,
        /// The raw `Retry-After` header, if any.
        retry_after: Option<&'a str>,
        /// The response body, possibly empty or not JSON.
        body: &'a str,
    },
    /// No answer: connection, DNS, TLS or timeout failure.
    Transport,
    /// A failure that is neither: an unreadable response, a missing token, and the like.
    Unexpected,
}

/// The owned form of [`Failure`], read out of an `rspotify` error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Extracted {
    Status {
        status: u16,
        retry_after: Option<String>,
        body: String,
    },
    Transport,
    Unexpected,
}

impl Extracted {
    /// Reads the status, the `Retry-After` header and the body of an unsuccessful
    /// response. A body that cannot be read is taken as empty.
    pub(crate) async fn from_client_error(error: ClientError) -> Self {
        let ClientError::Http(http) = error else {
            return Self::Unexpected;
        };
        match *http {
            HttpError::Client(_) => Self::Transport,
            HttpError::StatusCode(response) => {
                let status = response.status().as_u16();
                let retry_after = response
                    .headers()
                    .get("retry-after")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let body = response.text().await.unwrap_or_default();
                Self::Status {
                    status,
                    retry_after,
                    body,
                }
            }
        }
    }

    pub(crate) fn failure(&self) -> Failure<'_> {
        match self {
            Self::Status {
                status,
                retry_after,
                body,
            } => Failure::Status {
                status: *status,
                retry_after: retry_after.as_deref(),
                body,
            },
            Self::Transport => Failure::Transport,
            Self::Unexpected => Failure::Unexpected,
        }
    }
}

/// Translates a failed Web API request. The connection refreshes the access token before
/// each request, so a 401 means Spotify no longer accepts the credentials.
pub(crate) fn to_error(failure: Failure<'_>) -> Error {
    match failure {
        Failure::Transport => Error::Unreachable,
        Failure::Unexpected => Error::Other,
        Failure::Status {
            status,
            retry_after,
            body,
        } => match status {
            401 => Error::SessionEnded,
            403 if reason(body).as_deref() == Some("PREMIUM_REQUIRED") => Error::PremiumRequired,
            404 if reason(body).as_deref() == Some("NO_ACTIVE_DEVICE") => Error::DeviceUnavailable,
            429 => rate_limited(retry_after),
            _ => Error::Other,
        },
    }
}

/// Translates a failed refresh of the access token. The Accounts service answers 400
/// (`invalid_grant`, `invalid_client`) or 401 when it no longer accepts the refresh token
/// or the Client ID: the session has ended.
pub(crate) fn refresh_error(failure: Failure<'_>) -> Error {
    match failure {
        Failure::Transport => Error::Unreachable,
        Failure::Unexpected => Error::Other,
        Failure::Status {
            status,
            retry_after,
            ..
        } => match status {
            400 | 401 => Error::SessionEnded,
            429 => rate_limited(retry_after),
            _ => Error::Other,
        },
    }
}

fn rate_limited(retry_after: Option<&str>) -> Error {
    Error::RateLimited {
        retry_after: retry_after
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map_or(DEFAULT_RETRY_AFTER, Duration::from_secs),
    }
}

/// The `reason` of a player error body, `{"error":{"status":…,"message":…,"reason":…}}`.
fn reason(body: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Body {
        error: Inner,
    }
    #[derive(Deserialize)]
    struct Inner {
        reason: Option<String>,
    }
    serde_json::from_str::<Body>(body).ok()?.error.reason
}

#[cfg(test)]
mod tests {
    use super::*;
    use encore_core::shared::Error;
    use std::time::Duration;

    fn status(status: u16, retry_after: Option<&str>, body: &str) -> Error {
        to_error(Failure::Status {
            status,
            retry_after,
            body,
        })
    }

    fn player_error(status: u16, reason: &str) -> String {
        format!(
            r#"{{"error":{{"status":{status},"message":"Player command failed","reason":"{reason}"}}}}"#
        )
    }

    #[test]
    fn unauthorized_after_refresh_ends_the_session() {
        let body = r#"{"error":{"status":401,"message":"The access token expired"}}"#;
        assert_eq!(status(401, None, body), Error::SessionEnded);
    }

    #[test]
    fn forbidden_for_lack_of_premium_requires_premium() {
        let body = player_error(403, "PREMIUM_REQUIRED");
        assert_eq!(status(403, None, &body), Error::PremiumRequired);
    }

    #[test]
    fn forbidden_for_another_reason_is_other() {
        let body = player_error(403, "UNKNOWN");
        assert_eq!(status(403, None, &body), Error::Other);
        assert_eq!(status(403, None, ""), Error::Other);
    }

    #[test]
    fn not_found_without_active_device_is_device_unavailable() {
        let body = player_error(404, "NO_ACTIVE_DEVICE");
        assert_eq!(status(404, None, &body), Error::DeviceUnavailable);
    }

    #[test]
    fn not_found_for_another_reason_is_other() {
        let body = r#"{"error":{"status":404,"message":"Not found."}}"#;
        assert_eq!(status(404, None, body), Error::Other);
    }

    #[test]
    fn too_many_requests_carries_retry_after() {
        assert_eq!(
            status(429, Some("7"), ""),
            Error::RateLimited {
                retry_after: Duration::from_secs(7)
            }
        );
        assert_eq!(
            status(429, Some(" 30 "), ""),
            Error::RateLimited {
                retry_after: Duration::from_secs(30)
            }
        );
    }

    #[test]
    fn too_many_requests_without_a_usable_retry_after_waits_the_default() {
        let expected = Error::RateLimited {
            retry_after: DEFAULT_RETRY_AFTER,
        };
        assert_eq!(status(429, None, ""), expected);
        assert_eq!(status(429, Some(""), ""), expected);
        assert_eq!(status(429, Some("soon"), ""), expected);
        assert_eq!(status(429, Some("-3"), ""), expected);
        assert_eq!(
            status(429, Some("Wed, 21 Oct 2026 07:28:00 GMT"), ""),
            expected
        );
    }

    #[test]
    fn default_retry_after_is_five_seconds() {
        assert_eq!(DEFAULT_RETRY_AFTER, Duration::from_secs(5));
    }

    #[test]
    fn transport_failure_is_unreachable() {
        assert_eq!(to_error(Failure::Transport), Error::Unreachable);
    }

    #[test]
    fn any_other_status_is_other() {
        for code in [400, 500, 502, 503] {
            assert_eq!(status(code, None, ""), Error::Other, "status {code}");
        }
    }

    #[test]
    fn reason_is_read_from_a_player_error_body() {
        assert_eq!(
            reason(&player_error(403, "PREMIUM_REQUIRED")),
            Some("PREMIUM_REQUIRED".to_owned())
        );
        assert_eq!(reason(r#"{"error":{"status":404,"message":"x"}}"#), None);
        assert_eq!(reason("<html>not json</html>"), None);
    }

    #[test]
    fn an_unexpected_failure_is_other() {
        assert_eq!(to_error(Failure::Unexpected), Error::Other);
    }

    mod refresh {
        use super::*;

        fn refresh(status: u16, retry_after: Option<&str>, body: &str) -> Error {
            refresh_error(Failure::Status {
                status,
                retry_after,
                body,
            })
        }

        #[test]
        fn a_refused_refresh_token_ends_the_session() {
            let body = r#"{"error":"invalid_grant","error_description":"Refresh token revoked"}"#;
            assert_eq!(refresh(400, None, body), Error::SessionEnded);
        }

        #[test]
        fn a_refused_client_ends_the_session() {
            let body = r#"{"error":"invalid_client","error_description":"Invalid client"}"#;
            assert_eq!(refresh(400, None, body), Error::SessionEnded);
            assert_eq!(refresh(401, None, body), Error::SessionEnded);
        }

        #[test]
        fn a_transport_failure_is_unreachable() {
            assert_eq!(refresh_error(Failure::Transport), Error::Unreachable);
        }

        #[test]
        fn too_many_requests_is_rate_limited() {
            assert_eq!(
                refresh(429, Some("3"), ""),
                Error::RateLimited {
                    retry_after: Duration::from_secs(3)
                }
            );
        }

        #[test]
        fn a_server_error_or_an_unexpected_failure_is_other() {
            assert_eq!(refresh(500, None, ""), Error::Other);
            assert_eq!(refresh(503, None, ""), Error::Other);
            assert_eq!(refresh_error(Failure::Unexpected), Error::Other);
        }
    }

    mod extraction {
        use super::*;
        use rspotify::ClientError;
        use rspotify::http::HttpError;

        fn status_error(status: u16, headers: &[(&str, &str)], body: &str) -> ClientError {
            let mut response = http::Response::builder().status(status);
            for (name, value) in headers {
                response = response.header(*name, *value);
            }
            let response = reqwest::Response::from(response.body(body.to_owned()).unwrap());
            ClientError::Http(Box::new(HttpError::StatusCode(response)))
        }

        #[tokio::test]
        async fn a_status_keeps_its_code_retry_after_and_body() {
            let error = status_error(429, &[("Retry-After", "7")], "slow down");

            let extracted = Extracted::from_client_error(error).await;

            assert_eq!(
                extracted,
                Extracted::Status {
                    status: 429,
                    retry_after: Some("7".to_owned()),
                    body: "slow down".to_owned(),
                }
            );
            assert_eq!(
                extracted.failure(),
                Failure::Status {
                    status: 429,
                    retry_after: Some("7"),
                    body: "slow down",
                }
            );
        }

        #[tokio::test]
        async fn a_status_without_retry_after_or_body() {
            let extracted = Extracted::from_client_error(status_error(404, &[], "")).await;

            assert_eq!(
                extracted,
                Extracted::Status {
                    status: 404,
                    retry_after: None,
                    body: String::new(),
                }
            );
        }

        #[tokio::test]
        async fn a_request_that_got_no_answer_is_transport() {
            // Port 1 on the loopback address: nothing listens, nothing leaves the machine.
            let refused = reqwest::Client::new()
                .get("http://127.0.0.1:1/")
                .send()
                .await
                .unwrap_err();
            let error = ClientError::Http(Box::new(HttpError::Client(refused)));

            let extracted = Extracted::from_client_error(error).await;

            assert_eq!(extracted, Extracted::Transport);
            assert_eq!(extracted.failure(), Failure::Transport);
        }

        #[tokio::test]
        async fn anything_else_is_unexpected() {
            let extracted = Extracted::from_client_error(ClientError::InvalidToken).await;

            assert_eq!(extracted, Extracted::Unexpected);
            assert_eq!(extracted.failure(), Failure::Unexpected);
        }
    }
}
