//! Signing in through the system browser and the loopback redirect.

use std::net::SocketAddr;

use encore_core::shared::Error;
use rspotify::clients::OAuthClient;

use super::callback::Callback;
use super::listener::Listener;
use crate::shared::{Connection, Endpoints, Extracted, Failure, Persist, new_client};

/// The redirect URI for a listener bound to `address`. For the production address it is
/// the one registered with Spotify.
pub(crate) fn redirect_uri(address: SocketAddr) -> String {
    format!("http://{address}/callback")
}

/// Signs in through the system browser.
///
/// Binds `address` first: if it is taken, the browser is not opened. Then opens the
/// authorization page with `open_browser`, waits for the redirect, and exchanges the code.
/// Dropping the returned future cancels the sign-in and frees the address.
pub(crate) async fn sign_in(
    client_id: &str,
    address: SocketAddr,
    endpoints: &Endpoints,
    open_browser: impl FnOnce(&str) -> std::io::Result<()>,
    persist: Persist,
) -> Result<Connection, Error> {
    let listener = Listener::bind(address).await?;
    let mut client = new_client(client_id, &redirect_uri(listener.local_addr()), endpoints);
    let url = client.get_authorize_url(None).map_err(|_| Error::Other)?;
    open_browser(&url).map_err(|_| Error::Other)?;
    let code = authorization_code(listener.receive(&client.oauth.state).await?)?;
    if let Err(error) = client.request_token(&code).await {
        let extracted = Extracted::from_client_error(error).await;
        return Err(exchange_error(extracted.failure()));
    }
    Ok(Connection::new(client, persist))
}

/// Translates a failed exchange of the authorization code. The Accounts service answers
/// 400 or 401 when it refuses the Client ID, the code, or the redirect URI.
pub(crate) fn exchange_error(failure: Failure<'_>) -> Error {
    match failure {
        Failure::Transport => Error::Unreachable,
        Failure::Status {
            status: 400 | 401, ..
        } => Error::ClientRejected,
        Failure::Status { .. } | Failure::Unexpected => Error::Other,
    }
}

/// The authorization code the browser brought back, or why there is none.
pub(crate) fn authorization_code(callback: Callback) -> Result<String, Error> {
    match callback {
        Callback::Code(code) => Ok(code),
        Callback::Error(error) if error == "access_denied" => Err(Error::AccessDenied),
        Callback::Error(_) => Err(Error::ClientRejected),
        Callback::StateMismatch | Callback::Unrelated => Err(Error::Other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::callback::Callback;
    use encore_core::shared::Error;

    #[test]
    fn a_code_is_kept_for_the_exchange() {
        assert_eq!(
            authorization_code(Callback::Code("abc".to_owned())),
            Ok("abc".to_owned())
        );
    }

    #[test]
    fn access_denied_is_access_denied() {
        assert_eq!(
            authorization_code(Callback::Error("access_denied".to_owned())),
            Err(Error::AccessDenied)
        );
    }

    #[test]
    fn any_other_error_parameter_is_a_rejected_client() {
        for error in [
            "invalid_client",
            "invalid_request",
            "unsupported_response_type",
            "",
        ] {
            assert_eq!(
                authorization_code(Callback::Error(error.to_owned())),
                Err(Error::ClientRejected),
                "error={error}"
            );
        }
    }

    #[test]
    fn a_state_mismatch_is_other() {
        assert_eq!(
            authorization_code(Callback::StateMismatch),
            Err(Error::Other)
        );
    }

    #[test]
    fn an_unrelated_request_is_other() {
        assert_eq!(authorization_code(Callback::Unrelated), Err(Error::Other));
    }

    mod exchange {
        use super::*;
        use crate::shared::Failure;

        fn exchange(status: u16, body: &str) -> Error {
            exchange_error(Failure::Status {
                status,
                retry_after: None,
                body,
            })
        }

        #[test]
        fn a_refused_code_or_client_is_a_rejected_client() {
            // A redirect URI that does not match the registered one is refused here.
            let body = r#"{"error":"invalid_grant","error_description":"Invalid redirect URI"}"#;
            assert_eq!(exchange(400, body), Error::ClientRejected);
            let body = r#"{"error":"invalid_client","error_description":"Invalid client"}"#;
            assert_eq!(exchange(400, body), Error::ClientRejected);
            assert_eq!(exchange(401, body), Error::ClientRejected);
        }

        #[test]
        fn a_transport_failure_is_unreachable() {
            assert_eq!(exchange_error(Failure::Transport), Error::Unreachable);
        }

        #[test]
        fn a_server_error_or_an_unexpected_failure_is_other() {
            assert_eq!(exchange(500, ""), Error::Other);
            assert_eq!(exchange_error(Failure::Unexpected), Error::Other);
        }
    }

    mod flow {
        use super::*;
        use crate::session::listener::REDIRECT_ADDRESS;
        use crate::shared::stub::{Stub, closed_address, response, token_response};
        use crate::shared::{Endpoints, Persist, REDIRECT_URI};
        use std::net::SocketAddr;
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpStream;

        fn ephemeral() -> SocketAddr {
            "127.0.0.1:0".parse().unwrap()
        }

        fn no_persist() -> Persist {
            Arc::new(|_: &str| {})
        }

        fn endpoints(auth: String) -> Endpoints {
            Endpoints {
                api: "http://127.0.0.1:1/v1/".to_owned(),
                auth,
            }
        }

        fn query(url: &str) -> Vec<(String, String)> {
            let (_, query) = url.split_once('?').unwrap();
            form_urlencoded::parse(query.as_bytes())
                .into_owned()
                .collect()
        }

        fn param(url: &str, key: &str) -> String {
            query(url)
                .into_iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value)
                .unwrap()
        }

        /// A stand-in for the system browser: the user answers on Spotify's page, and the
        /// browser follows the redirect with `answer(state)` as the query string.
        fn browser(
            answer: impl FnOnce(&str) -> String + Send + 'static,
            opened: Arc<Mutex<Vec<String>>>,
        ) -> impl FnOnce(&str) -> std::io::Result<()> {
            move |url: &str| {
                opened.lock().unwrap().push(url.to_owned());
                let redirect = param(url, "redirect_uri");
                let query = answer(&param(url, "state"));
                let authority = redirect
                    .strip_prefix("http://")
                    .and_then(|rest| rest.split_once('/'))
                    .map(|(authority, _)| authority.to_owned())
                    .unwrap();
                tokio::spawn(async move {
                    let mut stream = TcpStream::connect(&authority).await.unwrap();
                    let request =
                        format!("GET /callback?{query} HTTP/1.1\r\nHost: {authority}\r\n\r\n");
                    stream.write_all(request.as_bytes()).await.unwrap();
                    let mut page = String::new();
                    let _ = stream.read_to_string(&mut page).await;
                });
                Ok(())
            }
        }

        #[test]
        fn the_redirect_uri_is_the_one_registered_with_spotify() {
            assert_eq!(redirect_uri(REDIRECT_ADDRESS), REDIRECT_URI);
        }

        #[tokio::test]
        async fn approval_in_the_browser_signs_in() {
            let accounts = Stub::serve(vec![token_response("access", Some("refresh-1"))]).await;
            let opened = Arc::new(Mutex::new(Vec::new()));

            let connection = sign_in(
                "my-client-id",
                ephemeral(),
                &endpoints(accounts.url("")),
                browser(
                    |state| format!("code=the-code&state={state}"),
                    opened.clone(),
                ),
                no_persist(),
            )
            .await
            .unwrap();

            assert_eq!(
                connection.refresh_token().await.as_deref(),
                Some("refresh-1")
            );
            let url = opened.lock().unwrap()[0].clone();
            assert_eq!(param(&url, "client_id"), "my-client-id");
            let requests = accounts.requests();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].target, "/api/token");
            assert_eq!(
                requests[0].form("grant_type").as_deref(),
                Some("authorization_code")
            );
            assert_eq!(requests[0].form("code").as_deref(), Some("the-code"));
            assert_eq!(
                requests[0].form("redirect_uri"),
                Some(param(&url, "redirect_uri"))
            );
            assert!(requests[0].form("code_verifier").is_some());
            assert_eq!(
                requests[0].form("client_id").as_deref(),
                Some("my-client-id")
            );
        }

        #[tokio::test]
        async fn the_redirect_uri_follows_the_bound_address() {
            let accounts = Stub::serve(vec![token_response("access", Some("r"))]).await;
            let opened = Arc::new(Mutex::new(Vec::new()));
            let taken = std::net::TcpListener::bind(ephemeral()).unwrap();
            let address = taken.local_addr().unwrap();
            drop(taken);

            sign_in(
                "id",
                address,
                &endpoints(accounts.url("")),
                browser(|state| format!("code=c&state={state}"), opened.clone()),
                no_persist(),
            )
            .await
            .unwrap();

            let url = opened.lock().unwrap()[0].clone();
            assert_eq!(
                param(&url, "redirect_uri"),
                format!("http://{address}/callback")
            );
        }

        #[tokio::test]
        async fn address_in_use_does_not_open_the_browser() {
            let taken = std::net::TcpListener::bind(ephemeral()).unwrap();
            let opened = Arc::new(Mutex::new(Vec::new()));

            let result = sign_in(
                "id",
                taken.local_addr().unwrap(),
                &endpoints("http://127.0.0.1:1/".to_owned()),
                browser(|state| format!("code=c&state={state}"), opened.clone()),
                no_persist(),
            )
            .await;

            assert_eq!(result.err(), Some(Error::AddressInUse));
            assert!(opened.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn access_denied_in_the_browser() {
            let closed = closed_address().await;

            let result = sign_in(
                "id",
                ephemeral(),
                &endpoints(format!("http://{closed}/")),
                browser(
                    |state| format!("error=access_denied&state={state}"),
                    Arc::default(),
                ),
                no_persist(),
            )
            .await;

            assert_eq!(result.err(), Some(Error::AccessDenied));
        }

        #[tokio::test]
        async fn a_forged_state_is_other_and_nothing_is_exchanged() {
            let accounts = Stub::serve(vec![token_response("access", Some("r"))]).await;

            let result = sign_in(
                "id",
                ephemeral(),
                &endpoints(accounts.url("")),
                browser(|_| "code=c&state=forged".to_owned(), Arc::default()),
                no_persist(),
            )
            .await;

            assert_eq!(result.err(), Some(Error::Other));
            assert!(accounts.requests().is_empty());
        }

        #[tokio::test]
        async fn a_refused_exchange_is_a_rejected_client() {
            let accounts = Stub::serve(vec![response(
                "400 Bad Request",
                &[("Content-Type", "application/json")],
                r#"{"error":"invalid_grant","error_description":"Invalid redirect URI"}"#,
            )])
            .await;

            let result = sign_in(
                "id",
                ephemeral(),
                &endpoints(accounts.url("")),
                browser(|state| format!("code=c&state={state}"), Arc::default()),
                no_persist(),
            )
            .await;

            assert_eq!(result.err(), Some(Error::ClientRejected));
        }

        #[tokio::test]
        async fn an_unreachable_accounts_service_is_unreachable() {
            let closed = closed_address().await;

            let result = sign_in(
                "id",
                ephemeral(),
                &endpoints(format!("http://{closed}/")),
                browser(|state| format!("code=c&state={state}"), Arc::default()),
                no_persist(),
            )
            .await;

            assert_eq!(result.err(), Some(Error::Unreachable));
        }

        #[tokio::test]
        async fn a_browser_that_cannot_be_opened_is_other() {
            let result = sign_in(
                "id",
                ephemeral(),
                &endpoints("http://127.0.0.1:1/".to_owned()),
                |_: &str| Err(std::io::Error::other("no browser")),
                no_persist(),
            )
            .await;

            assert_eq!(result.err(), Some(Error::Other));
        }
    }

    mod send {
        use super::*;
        use crate::shared::{Endpoints, Persist};
        use std::sync::Arc;

        fn assert_send<T: Send>(_: T) {}

        /// The adapters run inside tasks spawned on a multi-threaded runtime.
        #[test]
        fn sign_in_is_send() {
            let check = |endpoints: &Endpoints| {
                let persist: Persist = Arc::new(|_: &str| {});
                assert_send(sign_in(
                    "id",
                    "127.0.0.1:0".parse().unwrap(),
                    endpoints,
                    |url: &str| open::that_detached(url),
                    persist,
                ));
            };
            let _ = check;
        }
    }
}
