//! The refresh token in the system keyring (Secret Service on Linux, Keychain on macOS).
//!
//! Not exercised by automated tests: they must not touch the user's keyring.
//! The keyring calls block, so they run on Tokio's blocking pool.

use keyring::{Entry, Error as KeyringError};

const SERVICE: &str = "encore";
const USER: &str = "spotify-refresh-token";

/// The keyring is locked, absent, or refused the operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyringUnavailable;

/// The stored refresh token; `None` when there is none.
pub(crate) async fn load_refresh_token() -> Result<Option<String>, KeyringUnavailable> {
    blocking(|| match entry()?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(_) => Err(KeyringUnavailable),
    })
    .await
}

pub(crate) async fn save_refresh_token(token: String) -> Result<(), KeyringUnavailable> {
    blocking(move || {
        entry()?
            .set_password(&token)
            .map_err(|_| KeyringUnavailable)
    })
    .await
}

/// Removes the stored refresh token; succeeds when there was none.
pub(crate) async fn delete_refresh_token() -> Result<(), KeyringUnavailable> {
    blocking(|| match entry()?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(_) => Err(KeyringUnavailable),
    })
    .await
}

fn entry() -> Result<Entry, KeyringUnavailable> {
    Entry::new(SERVICE, USER).map_err(|_| KeyringUnavailable)
}

async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, KeyringUnavailable> + Send + 'static,
) -> Result<T, KeyringUnavailable> {
    tokio::task::spawn_blocking(operation)
        .await
        .unwrap_or(Err(KeyringUnavailable))
}
