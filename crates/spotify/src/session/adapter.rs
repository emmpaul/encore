//! The real `session::Port`: config file, system browser, loopback listener, keyring.

use std::net::SocketAddr;

use encore_core::session::{Port, SignInOutcome};
use encore_core::shared::Error;

use super::config::ConfigFile;
use super::listener::REDIRECT_ADDRESS;
use super::sign_in::sign_in;
use crate::shared::{Connection, CredentialStore, Endpoints, KeyringUnavailable, Slot};

/// Signs in and out, restores the Session, and stores the Client ID.
pub struct SessionAdapter {
    slot: Slot,
    credentials: CredentialStore,
    config: Option<ConfigFile>,
    endpoints: Endpoints,
    address: SocketAddr,
}

impl SessionAdapter {
    pub(crate) fn new(
        slot: Slot,
        credentials: CredentialStore,
        config: Option<ConfigFile>,
        endpoints: Endpoints,
        address: SocketAddr,
    ) -> Self {
        Self {
            slot,
            credentials,
            config,
            endpoints,
            address,
        }
    }

    /// The adapter for the real Spotify, the platform config directory and the
    /// registered redirect address.
    pub(crate) fn production(slot: Slot) -> Self {
        Self::new(
            slot,
            CredentialStore::system(),
            ConfigFile::in_default_directory(),
            Endpoints::spotify(),
            REDIRECT_ADDRESS,
        )
    }

    #[cfg(test)]
    pub(crate) fn slot(&self) -> &Slot {
        &self.slot
    }
}

impl Port for SessionAdapter {
    async fn load_client_id(&self) -> Option<String> {
        self.config.as_ref()?.load_client_id().ok().flatten()
    }

    async fn save_client_id(&self, client_id: &str) {
        let saved = match &self.config {
            Some(config) => config.save_client_id(client_id),
            None => Err(Error::Other),
        };
        if saved.is_err() {
            eprintln!("encore: could not store the Client ID in the configuration file");
        }
    }

    async fn restore_session(&self, client_id: &str) -> Result<bool, Error> {
        let Ok(Some(refresh_token)) = self.credentials.load().await else {
            return Ok(false);
        };
        let generation = self.credentials.begin();
        let connection = Connection::restore(
            client_id,
            &refresh_token,
            &self.endpoints,
            self.credentials.persist(generation),
        )
        .await?;
        *self.slot.write().await = Some(connection);
        Ok(true)
    }

    /// Cancelling drops this future: the attempt then ends, and a refresh token it
    /// stored is removed.
    async fn start_sign_in(&self, client_id: &str) -> Result<SignInOutcome, Error> {
        let attempt = self.credentials.attempt();
        let connection = sign_in(
            client_id,
            self.address,
            &self.endpoints,
            |url: &str| open::that_detached(url),
            self.credentials.persist(attempt.generation()),
        )
        .await?;
        let saved = match connection.refresh_token().await {
            Some(refresh_token) => {
                self.credentials
                    .save(attempt.generation(), refresh_token)
                    .await
            }
            None => Err(KeyringUnavailable),
        };
        *self.slot.write().await = Some(connection);
        attempt.keep();
        Ok(sign_in_outcome(saved))
    }

    /// Clones of the Connection may still be refreshing: `forget` stops their writes.
    async fn sign_out(&self) {
        *self.slot.write().await = None;
        if self.credentials.forget().await.is_err() {
            eprintln!("encore: could not remove the credentials from the system keyring");
        }
    }
}

/// A keyring that cannot be written does not fail the sign-in: it is reported.
pub(crate) fn sign_in_outcome(saved: Result<(), KeyringUnavailable>) -> SignInOutcome {
    SignInOutcome {
        keyring_unavailable: saved.is_err(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::config::ConfigFile;
    use crate::shared::{CredentialStore, Endpoints, KeyringUnavailable, Slot};
    use encore_core::session::{Port, SignInOutcome};
    use encore_core::shared::Error;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "encore-spotify-adapter-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Endpoints on a loopback port where nothing listens: even a faulty test cannot
    /// reach Spotify.
    fn nowhere() -> Endpoints {
        Endpoints {
            api: "http://127.0.0.1:1/v1/".to_owned(),
            auth: "http://127.0.0.1:1/".to_owned(),
        }
    }

    fn adapter(config: Option<ConfigFile>) -> SessionAdapter {
        SessionAdapter::new(
            Slot::default(),
            CredentialStore::unavailable(),
            config,
            nowhere(),
            "127.0.0.1:0".parse().unwrap(),
        )
    }

    #[test]
    fn a_stored_refresh_token_means_the_keyring_was_available() {
        assert_eq!(
            sign_in_outcome(Ok(())),
            SignInOutcome {
                keyring_unavailable: false
            }
        );
    }

    #[test]
    fn a_keyring_that_cannot_be_written_is_reported_not_failed() {
        assert_eq!(
            sign_in_outcome(Err(KeyringUnavailable)),
            SignInOutcome {
                keyring_unavailable: true
            }
        );
    }

    #[tokio::test]
    async fn the_client_id_is_saved_then_loaded() {
        let dir = TempDir::new();
        let adapter = adapter(Some(ConfigFile::in_directory(&dir.0)));

        assert_eq!(adapter.load_client_id().await, None);
        adapter.save_client_id("abc123").await;
        assert_eq!(adapter.load_client_id().await, Some("abc123".to_owned()));
    }

    #[tokio::test]
    async fn an_unreadable_config_file_gives_no_client_id() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join("config.toml"), "client_id = [").unwrap();
        let adapter = adapter(Some(ConfigFile::in_directory(&dir.0)));

        assert_eq!(adapter.load_client_id().await, None);
    }

    #[tokio::test]
    async fn without_a_config_directory_nothing_is_stored() {
        let adapter = adapter(None);

        adapter.save_client_id("abc123").await;
        assert_eq!(adapter.load_client_id().await, None);
    }

    #[tokio::test]
    async fn sign_in_reports_a_taken_address_without_opening_the_browser() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let adapter = SessionAdapter::new(
            Slot::default(),
            CredentialStore::unavailable(),
            None,
            nowhere(),
            taken.local_addr().unwrap(),
        );

        assert_eq!(
            adapter.start_sign_in("abc123").await,
            Err(Error::AddressInUse)
        );
    }

    #[test]
    fn the_adapter_can_be_shared_across_threads() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<SessionAdapter>();
    }
}
