//! Construction of the `rspotify` client: Authorization Code with PKCE, no client secret.

use rspotify::{AuthCodePkceSpotify, Config, Credentials, OAuth, scopes};

/// Where the Web API and the Accounts service are. Tests point them at local servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Endpoints {
    pub(crate) api: String,
    pub(crate) auth: String,
}

impl Endpoints {
    pub(crate) fn spotify() -> Self {
        Self {
            api: rspotify::DEFAULT_API_BASE_URL.to_owned(),
            auth: rspotify::DEFAULT_AUTH_BASE_URL.to_owned(),
        }
    }
}

/// A client for `client_id`, holding no token yet.
///
/// Tokens are never cached in a file. Refreshing is not left to `rspotify`: the
/// connection refreshes explicitly, so it can keep the refresh token when Spotify sends
/// none, persist it, and tell a refused refresh apart from a failed request.
pub(crate) fn new_client(
    client_id: &str,
    redirect_uri: &str,
    endpoints: &Endpoints,
) -> AuthCodePkceSpotify {
    let oauth = OAuth {
        redirect_uri: redirect_uri.to_owned(),
        scopes: scopes!("user-read-playback-state", "user-modify-playback-state"),
        ..OAuth::default()
    };
    let config = Config {
        api_base_url: endpoints.api.clone(),
        auth_base_url: endpoints.auth.clone(),
        token_cached: false,
        token_refreshing: false,
        ..Config::default()
    };
    AuthCodePkceSpotify::with_config(Credentials::new_pkce(client_id), oauth, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn client() -> rspotify::AuthCodePkceSpotify {
        new_client(
            "my-client-id",
            "http://127.0.0.1:8898/callback",
            &Endpoints::spotify(),
        )
    }

    #[test]
    fn uses_the_client_id_without_a_secret() {
        let client = client();
        assert_eq!(client.creds.id, "my-client-id");
        assert_eq!(client.creds.secret, None);
    }

    #[test]
    fn asks_for_exactly_the_two_playback_scopes() {
        let expected: HashSet<String> = ["user-read-playback-state", "user-modify-playback-state"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(client().oauth.scopes, expected);
    }

    #[test]
    fn uses_the_given_redirect_uri() {
        assert_eq!(
            client().oauth.redirect_uri,
            "http://127.0.0.1:8898/callback"
        );
    }

    #[test]
    fn never_caches_tokens_in_a_file_and_never_refreshes_on_its_own() {
        let client = client();
        assert!(!client.config.token_cached);
        assert!(!client.config.token_refreshing);
        assert!(client.config.token_callback_fn.is_none());
    }

    #[test]
    fn talks_to_spotify_by_default() {
        let client = client();
        assert_eq!(client.config.api_base_url, "https://api.spotify.com/v1/");
        assert_eq!(client.config.auth_base_url, "https://accounts.spotify.com/");
    }

    #[test]
    fn endpoints_can_point_elsewhere() {
        let endpoints = Endpoints {
            api: "http://127.0.0.1:1/v1/".to_owned(),
            auth: "http://127.0.0.1:2/".to_owned(),
        };
        let client = new_client("id", "http://127.0.0.1:3/callback", &endpoints);
        assert_eq!(client.config.api_base_url, "http://127.0.0.1:1/v1/");
        assert_eq!(client.config.auth_base_url, "http://127.0.0.1:2/");
    }

    #[test]
    fn each_client_has_its_own_state() {
        assert_ne!(client().oauth.state, client().oauth.state);
    }

    #[test]
    fn the_authorize_url_carries_the_pkce_parameters_and_the_state() {
        let mut client = client();
        let url = client.get_authorize_url(None).unwrap();
        let query: Vec<(String, String)> = url
            .split_once('?')
            .map(|(_, query)| {
                form_urlencoded::parse(query.as_bytes())
                    .into_owned()
                    .collect()
            })
            .unwrap();
        let get = |key: &str| {
            query
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
        };

        assert!(
            url.starts_with("https://accounts.spotify.com/authorize?"),
            "{url}"
        );
        assert_eq!(get("client_id").as_deref(), Some("my-client-id"));
        assert_eq!(get("response_type").as_deref(), Some("code"));
        assert_eq!(
            get("redirect_uri").as_deref(),
            Some("http://127.0.0.1:8898/callback")
        );
        assert_eq!(get("code_challenge_method").as_deref(), Some("S256"));
        assert!(get("code_challenge").is_some());
        assert_eq!(get("state"), Some(client.oauth.state.clone()));
        let mut scopes: Vec<String> = get("scope").unwrap().split(' ').map(String::from).collect();
        scopes.sort();
        assert_eq!(
            scopes,
            ["user-modify-playback-state", "user-read-playback-state"]
        );
    }
}
