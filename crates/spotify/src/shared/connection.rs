//! An authenticated client, shared by the adapters, that refreshes its access token
//! itself before each request.

use std::future::Future;
use std::sync::Arc;

use encore_core::shared::Error;
use rspotify::clients::BaseClient;
use rspotify::{AuthCodePkceSpotify, ClientResult, Token};

use super::client::{Endpoints, new_client};
use super::failure::{Extracted, refresh_error, to_error};

/// Hands a new refresh token over for persistence. Spotify rotates refresh tokens
/// obtained with PKCE: once used, the previous one stops working.
pub(crate) type Persist = Arc<dyn Fn(&str) + Send + Sync>;

/// Where the adapters share the current Connection: filled by sign-in and restore,
/// emptied by sign-out.
pub(crate) type Slot = Arc<tokio::sync::RwLock<Option<Connection>>>;

/// An authenticated client. Clones share the same token.
#[derive(Clone)]
pub(crate) struct Connection {
    client: Arc<AuthCodePkceSpotify>,
    persist: Persist,
    /// Held while refreshing, so concurrent requests refresh once, not once each.
    refreshing: Arc<tokio::sync::Mutex<()>>,
}

impl Connection {
    /// Wraps a client that already holds a token, for example right after the code exchange.
    pub(crate) fn new(client: AuthCodePkceSpotify, persist: Persist) -> Self {
        Self {
            client: Arc::new(client),
            persist,
            refreshing: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// Resumes a Session from a stored refresh token by refreshing at once.
    pub(crate) async fn restore(
        client_id: &str,
        refresh_token: &str,
        endpoints: &Endpoints,
        persist: Persist,
    ) -> Result<Self, Error> {
        let client = new_client(client_id, super::REDIRECT_URI, endpoints);
        *client.token.lock().await.unwrap() = Some(Token {
            refresh_token: Some(refresh_token.to_owned()),
            expires_at: None,
            ..Token::default()
        });
        let connection = Self::new(client, persist);
        connection.ensure_fresh().await?;
        Ok(connection)
    }

    /// The current refresh token, if any.
    pub(crate) async fn refresh_token(&self) -> Option<String> {
        let token = self.client.token.lock().await.unwrap();
        token.as_ref().and_then(|token| token.refresh_token.clone())
    }

    /// Refreshes the access token if it has expired or is about to.
    pub(crate) async fn ensure_fresh(&self) -> Result<(), Error> {
        let _refreshing = self.refreshing.lock().await;
        let previous = {
            let token = self.client.token.lock().await.unwrap();
            match token.as_ref() {
                Some(token) if !token.is_expired() => return Ok(()),
                Some(token) => token.refresh_token.clone(),
                None => None,
            }
        };
        let Some(previous) = previous else {
            return Err(Error::SessionEnded);
        };
        let mut token = match self.client.refetch_token().await {
            Ok(Some(token)) => token,
            Ok(None) => return Err(Error::SessionEnded),
            Err(error) => {
                let extracted = Extracted::from_client_error(error).await;
                return Err(refresh_error(extracted.failure()));
            }
        };
        match &token.refresh_token {
            Some(rotated) => (self.persist)(rotated),
            None => token.refresh_token = Some(previous),
        }
        *self.client.token.lock().await.unwrap() = Some(token);
        Ok(())
    }

    /// Runs one Web API request with a fresh access token and translates its failure.
    pub(crate) async fn call<T, F, Fut>(&self, request: F) -> Result<T, Error>
    where
        F: FnOnce(Arc<AuthCodePkceSpotify>) -> Fut,
        Fut: Future<Output = ClientResult<T>>,
    {
        self.ensure_fresh().await?;
        match request(Arc::clone(&self.client)).await {
            Ok(value) => Ok(value),
            Err(error) => Err(to_error(
                Extracted::from_client_error(error).await.failure(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::client::{Endpoints, new_client};
    use crate::shared::stub::{Stub, closed_address, response, token_response};
    use encore_core::shared::Error;
    use rspotify::Token;
    use rspotify::prelude::*;
    use std::sync::{Arc, Mutex};

    /// Records the refresh tokens handed over for persistence.
    fn recorder() -> (Persist, Arc<Mutex<Vec<String>>>) {
        let saved = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&saved);
        let persist: Persist =
            Arc::new(move |token: &str| sink.lock().unwrap().push(token.to_owned()));
        (persist, saved)
    }

    fn endpoints(api: &str, auth: &str) -> Endpoints {
        Endpoints {
            api: api.to_owned(),
            auth: auth.to_owned(),
        }
    }

    async fn connected(endpoints: &Endpoints, expired: bool, persist: Persist) -> Connection {
        let client = new_client("my-client-id", "http://127.0.0.1:8898/callback", endpoints);
        let expires_at = if expired {
            chrono::Utc::now() - chrono::TimeDelta::seconds(60)
        } else {
            chrono::Utc::now() + chrono::TimeDelta::seconds(3600)
        };
        *client.token.lock().await.unwrap() = Some(Token {
            access_token: "old-access".to_owned(),
            expires_at: Some(expires_at),
            refresh_token: Some("old-refresh".to_owned()),
            ..Token::default()
        });
        Connection::new(client, persist)
    }

    #[tokio::test]
    async fn restore_exchanges_the_refresh_token_and_persists_the_new_one() {
        let accounts = Stub::serve(vec![token_response("new-access", Some("new-refresh"))]).await;
        let (persist, saved) = recorder();

        let connection = Connection::restore(
            "my-client-id",
            "stored-refresh",
            &endpoints("http://127.0.0.1:1/v1/", &accounts.url("")),
            persist,
        )
        .await
        .unwrap();

        let requests = accounts.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].target, "/api/token");
        assert_eq!(
            requests[0].form("grant_type").as_deref(),
            Some("refresh_token")
        );
        assert_eq!(
            requests[0].form("refresh_token").as_deref(),
            Some("stored-refresh")
        );
        assert_eq!(
            requests[0].form("client_id").as_deref(),
            Some("my-client-id")
        );
        assert_eq!(*saved.lock().unwrap(), ["new-refresh"]);
        assert_eq!(
            connection.refresh_token().await.as_deref(),
            Some("new-refresh")
        );
    }

    #[tokio::test]
    async fn a_refresh_without_a_new_refresh_token_keeps_the_old_one() {
        let accounts = Stub::serve(vec![token_response("new-access", None)]).await;
        let (persist, saved) = recorder();

        let connection = Connection::restore(
            "my-client-id",
            "stored-refresh",
            &endpoints("http://127.0.0.1:1/v1/", &accounts.url("")),
            persist,
        )
        .await
        .unwrap();

        assert!(saved.lock().unwrap().is_empty());
        assert_eq!(
            connection.refresh_token().await.as_deref(),
            Some("stored-refresh")
        );
    }

    #[tokio::test]
    async fn a_refused_refresh_token_ends_the_session() {
        let accounts = Stub::serve(vec![response(
            "400 Bad Request",
            &[("Content-Type", "application/json")],
            r#"{"error":"invalid_grant","error_description":"Refresh token revoked"}"#,
        )])
        .await;
        let (persist, saved) = recorder();

        let restored = Connection::restore(
            "my-client-id",
            "stored-refresh",
            &endpoints("http://127.0.0.1:1/v1/", &accounts.url("")),
            persist,
        )
        .await;

        assert_eq!(restored.err(), Some(Error::SessionEnded));
        assert!(saved.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_unreachable_accounts_service_is_unreachable() {
        let closed = closed_address().await;
        let (persist, _) = recorder();

        let restored = Connection::restore(
            "my-client-id",
            "stored-refresh",
            &endpoints("http://127.0.0.1:1/v1/", &format!("http://{closed}/")),
            persist,
        )
        .await;

        assert_eq!(restored.err(), Some(Error::Unreachable));
    }

    #[tokio::test]
    async fn a_valid_token_is_not_refreshed() {
        let closed = closed_address().await;
        let (persist, saved) = recorder();
        let connection = connected(
            &endpoints("http://127.0.0.1:1/v1/", &format!("http://{closed}/")),
            false,
            persist,
        )
        .await;

        assert_eq!(connection.ensure_fresh().await, Ok(()));
        assert!(saved.lock().unwrap().is_empty());
        assert_eq!(
            connection.refresh_token().await.as_deref(),
            Some("old-refresh")
        );
    }

    #[tokio::test]
    async fn concurrent_requests_refresh_only_once() {
        // A second refresh with the same, now rotated, refresh token would be refused.
        let accounts = Stub::serve(vec![
            token_response("new-access", Some("new-refresh")),
            response("400 Bad Request", &[], r#"{"error":"invalid_grant"}"#),
        ])
        .await;
        let (persist, _) = recorder();
        let connection = connected(
            &endpoints("http://127.0.0.1:1/v1/", &accounts.url("")),
            true,
            persist,
        )
        .await;

        let (first, second) = tokio::join!(connection.ensure_fresh(), connection.ensure_fresh());

        assert_eq!((first, second), (Ok(()), Ok(())));
        assert_eq!(accounts.requests().len(), 1);
    }

    #[tokio::test]
    async fn call_refreshes_first_then_sends_the_new_access_token() {
        let accounts = Stub::serve(vec![token_response("new-access", Some("new-refresh"))]).await;
        let api = Stub::serve(vec![response("204 No Content", &[], "")]).await;
        let (persist, _) = recorder();
        let connection = connected(
            &endpoints(&api.url("v1/"), &accounts.url("")),
            true,
            persist,
        )
        .await;

        let result = connection
            .call(|client| async move { client.pause_playback(None).await })
            .await;

        assert_eq!(result, Ok(()));
        let requests = api.requests();
        assert_eq!(requests[0].target, "/v1/me/player/pause");
        assert!(
            requests[0]
                .headers
                .contains(&("authorization".to_owned(), "Bearer new-access".to_owned())),
            "{:?}",
            requests[0].headers
        );
    }

    #[tokio::test]
    async fn call_translates_a_failed_request() {
        let api = Stub::serve(vec![response(
            "429 Too Many Requests",
            &[("Retry-After", "12")],
            "",
        )])
        .await;
        let (persist, _) = recorder();
        let connection = connected(
            &endpoints(&api.url("v1/"), "http://127.0.0.1:1/"),
            false,
            persist,
        )
        .await;

        let result = connection
            .call(|client| async move { client.next_track(None).await })
            .await;

        assert_eq!(
            result,
            Err(Error::RateLimited {
                retry_after: std::time::Duration::from_secs(12)
            })
        );
    }

    #[tokio::test]
    async fn call_reports_a_failed_refresh_without_sending_the_request() {
        let accounts = Stub::serve(vec![response(
            "400 Bad Request",
            &[],
            r#"{"error":"invalid_grant"}"#,
        )])
        .await;
        let closed = closed_address().await;
        let (persist, _) = recorder();
        let connection = connected(
            &endpoints(&format!("http://{closed}/v1/"), &accounts.url("")),
            true,
            persist,
        )
        .await;

        let result = connection
            .call(|client| async move { client.next_track(None).await })
            .await;

        assert_eq!(result, Err(Error::SessionEnded));
    }
}
