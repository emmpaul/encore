//! What the `session` and `playback` adapters both need to talk to Spotify: the client,
//! the authenticated connection, the keyring entry and the translation of failures.
//! No domain behaviour.

mod client;
mod connection;
mod credentials;
mod failure;
#[cfg(test)]
pub(crate) mod stub;

pub(crate) use client::{Endpoints, new_client};
pub(crate) use connection::{Connection, Persist, Slot};
pub(crate) use credentials::{
    KeyringUnavailable, delete_refresh_token, load_refresh_token, save_refresh_token,
};
pub(crate) use failure::{Extracted, Failure};

/// The redirect URI to register in the Spotify Developer Dashboard.
pub(crate) const REDIRECT_URI: &str = "http://127.0.0.1:8898/callback";

#[cfg(test)]
mod tests {
    use super::*;

    /// The listener and the token exchange use this URI; the user registers the one
    /// `core` shows. They must be the same.
    #[test]
    fn the_redirect_uri_is_the_one_the_user_is_told_to_register() {
        let shown =
            encore_core::session::view_model(&encore_core::session::State::default()).redirect_uri;

        assert_eq!(REDIRECT_URI, shown);
    }
}
