//! The refresh token in the system keyring (Secret Service on Linux, Keychain on macOS).
//!
//! Every keyring operation runs one at a time, in the order it was started, on Tokio's
//! blocking pool, in a task of its own: dropping the future that started it does not
//! interrupt it halfway.
//!
//! Each sign-in and each restore starts a Generation. Signing out, or abandoning a
//! sign-in, ends it: a refresh token of an ended Generation is no longer written, and
//! one it already wrote is removed. So credentials never come back once the user has
//! signed out or cancelled, whatever request was still in flight.
//!
//! [`SystemKeyring`] is not exercised by automated tests: they must not touch the
//! user's keyring.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use keyring::{Entry, Error as KeyringError};
use tokio::sync::{Mutex, Notify};
use tokio::task::JoinHandle;

use super::connection::Persist;

const SERVICE: &str = "encore";
const USER: &str = "spotify-refresh-token";

/// The keyring is locked, absent, or refused the operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyringUnavailable;

/// Where the refresh token is kept. The calls block.
pub(crate) trait Keyring: Send + Sync + 'static {
    /// The stored refresh token; `None` when there is none.
    fn load(&self) -> Result<Option<String>, KeyringUnavailable>;
    fn save(&self, token: &str) -> Result<(), KeyringUnavailable>;
    /// Removes the stored refresh token; succeeds when there was none.
    fn delete(&self) -> Result<(), KeyringUnavailable>;
}

/// The operating system's keyring.
pub(crate) struct SystemKeyring;

impl SystemKeyring {
    fn entry() -> Result<Entry, KeyringUnavailable> {
        Entry::new(SERVICE, USER).map_err(|_| KeyringUnavailable)
    }
}

impl Keyring for SystemKeyring {
    fn load(&self) -> Result<Option<String>, KeyringUnavailable> {
        match Self::entry()?.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(_) => Err(KeyringUnavailable),
        }
    }

    fn save(&self, token: &str) -> Result<(), KeyringUnavailable> {
        Self::entry()?
            .set_password(token)
            .map_err(|_| KeyringUnavailable)
    }

    fn delete(&self) -> Result<(), KeyringUnavailable> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(_) => Err(KeyringUnavailable),
        }
    }
}

/// The sign-in or restore a refresh token belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Generation(u64);

/// The refresh token's store. Clones share the same keyring and Generations.
#[derive(Clone)]
pub(crate) struct CredentialStore {
    inner: Arc<Inner>,
}

struct Inner {
    keyring: Arc<dyn Keyring>,
    /// The Generation whose refresh tokens may be written.
    current: AtomicU64,
    /// Held across every keyring operation. Holds the Generation that wrote the stored
    /// refresh token, when this run wrote it.
    written: Mutex<Option<Generation>>,
    /// Keyring tasks not finished yet, and a signal when there are none left.
    running: AtomicUsize,
    idle: Notify,
}

impl CredentialStore {
    pub(crate) fn new(keyring: Arc<dyn Keyring>) -> Self {
        Self {
            inner: Arc::new(Inner {
                keyring,
                current: AtomicU64::new(0),
                written: Mutex::new(None),
                running: AtomicUsize::new(0),
                idle: Notify::new(),
            }),
        }
    }

    /// The store in the operating system's keyring.
    pub(crate) fn system() -> Self {
        Self::new(Arc::new(SystemKeyring))
    }

    /// A store whose keyring refuses everything: tests never touch the user's keyring.
    #[cfg(test)]
    pub(crate) fn unavailable() -> Self {
        struct Unavailable;
        impl Keyring for Unavailable {
            fn load(&self) -> Result<Option<String>, KeyringUnavailable> {
                Err(KeyringUnavailable)
            }
            fn save(&self, _: &str) -> Result<(), KeyringUnavailable> {
                Err(KeyringUnavailable)
            }
            fn delete(&self) -> Result<(), KeyringUnavailable> {
                Err(KeyringUnavailable)
            }
        }
        Self::new(Arc::new(Unavailable))
    }

    /// The stored refresh token; `None` when there is none.
    pub(crate) async fn load(&self) -> Result<Option<String>, KeyringUnavailable> {
        let inner = Arc::clone(&self.inner);
        self.spawn(async move {
            let _turn = inner.written.lock().await;
            let keyring = Arc::clone(&inner.keyring);
            blocking(move || keyring.load()).await
        })
        .await
        .unwrap_or(Err(KeyringUnavailable))
    }

    /// Starts a Generation, which ends the previous one.
    pub(crate) fn begin(&self) -> Generation {
        Generation(self.inner.current.fetch_add(1, Ordering::SeqCst) + 1)
    }

    /// Starts a Generation that ends when the returned attempt is dropped, unless it
    /// is kept first: an abandoned sign-in leaves no refresh token behind.
    pub(crate) fn attempt(&self) -> Attempt {
        Attempt {
            store: self.clone(),
            generation: self.begin(),
            kept: false,
        }
    }

    /// Stores `token` for `generation`; does nothing once that Generation has ended.
    pub(crate) async fn save(
        &self,
        generation: Generation,
        token: String,
    ) -> Result<(), KeyringUnavailable> {
        self.write(generation, token)
            .await
            .unwrap_or(Err(KeyringUnavailable))
    }

    /// Stores the rotated refresh tokens of `generation` in the background; a failure
    /// is logged, not reported.
    pub(crate) fn persist(&self, generation: Generation) -> Persist {
        let store = self.clone();
        Arc::new(move |token: &str| {
            let write = store.write(generation, token.to_owned());
            drop(store.spawn(async move {
                if !matches!(write.await, Ok(Ok(()))) {
                    eprintln!(
                        "encore: could not store the refreshed credentials in the system keyring"
                    );
                }
            }));
        })
    }

    /// Ends the current Generation and removes the stored refresh token, after any
    /// keyring operation already started.
    pub(crate) async fn forget(&self) -> Result<(), KeyringUnavailable> {
        self.inner.current.fetch_add(1, Ordering::SeqCst);
        let inner = Arc::clone(&self.inner);
        self.spawn(async move {
            let mut written = inner.written.lock().await;
            let keyring = Arc::clone(&inner.keyring);
            let deleted = blocking(move || keyring.delete()).await;
            if deleted.is_ok() {
                *written = None;
            }
            deleted
        })
        .await
        .unwrap_or(Err(KeyringUnavailable))
    }

    /// Ends `generation`, if no other has started since, and removes a refresh token it
    /// wrote, once the keyring operations already started are done.
    fn end(&self, generation: Generation) {
        let _ = self.inner.current.compare_exchange(
            generation.0,
            generation.0 + 1,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let inner = Arc::clone(&self.inner);
        drop(self.spawn(async move {
            let mut written = inner.written.lock().await;
            if *written != Some(generation) {
                return;
            }
            let keyring = Arc::clone(&inner.keyring);
            if blocking(move || keyring.delete()).await.is_ok() {
                *written = None;
            } else {
                eprintln!("encore: could not remove the credentials from the system keyring");
            }
        }));
    }

    /// Writes `token` for `generation` in a task of its own, unless that Generation has
    /// ended when its turn comes.
    fn write(
        &self,
        generation: Generation,
        token: String,
    ) -> JoinHandle<Result<(), KeyringUnavailable>> {
        let inner = Arc::clone(&self.inner);
        self.spawn(async move {
            let mut written = inner.written.lock().await;
            if inner.current.load(Ordering::SeqCst) != generation.0 {
                return Ok(());
            }
            let keyring = Arc::clone(&inner.keyring);
            blocking(move || keyring.save(&token)).await?;
            *written = Some(generation);
            Ok(())
        })
    }

    /// Runs `work` in a task that dropping the caller does not stop.
    fn spawn<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
    ) -> JoinHandle<T> {
        let inner = Arc::clone(&self.inner);
        inner.running.fetch_add(1, Ordering::SeqCst);
        tokio::spawn(async move {
            let output = work.await;
            if inner.running.fetch_sub(1, Ordering::SeqCst) == 1 {
                inner.idle.notify_waiters();
            }
            output
        })
    }

    /// Waits until no keyring operation is left running.
    #[cfg(test)]
    pub(crate) async fn settled(&self) {
        loop {
            let idle = self.inner.idle.notified();
            tokio::pin!(idle);
            idle.as_mut().enable();
            if self.inner.running.load(Ordering::SeqCst) == 0 {
                return;
            }
            idle.await;
        }
    }
}

/// A sign-in under way: its Generation ends when dropped, unless kept.
pub(crate) struct Attempt {
    store: CredentialStore,
    generation: Generation,
    kept: bool,
}

impl Attempt {
    pub(crate) fn generation(&self) -> Generation {
        self.generation
    }

    /// The sign-in completed: its refresh token stays.
    pub(crate) fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if !self.kept {
            self.store.end(self.generation);
        }
    }
}

async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, KeyringUnavailable> + Send + 'static,
) -> Result<T, KeyringUnavailable> {
    tokio::task::spawn_blocking(operation)
        .await
        .unwrap_or(Err(KeyringUnavailable))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;
    use std::sync::mpsc;

    /// A keyring in memory. The next save can be held until released.
    #[derive(Default)]
    struct FakeKeyring {
        stored: StdMutex<Option<String>>,
        hold: StdMutex<Option<(Arc<Notify>, mpsc::Receiver<()>)>>,
    }

    impl FakeKeyring {
        fn stored(&self) -> Option<String> {
            self.stored.lock().unwrap().clone()
        }

        /// Holds the next save once started: returns its start signal and its release.
        fn hold_next_save(&self) -> (Arc<Notify>, mpsc::Sender<()>) {
            let started = Arc::new(Notify::new());
            let (release, held) = mpsc::channel();
            *self.hold.lock().unwrap() = Some((Arc::clone(&started), held));
            (started, release)
        }
    }

    impl Keyring for FakeKeyring {
        fn load(&self) -> Result<Option<String>, KeyringUnavailable> {
            Ok(self.stored())
        }

        fn save(&self, token: &str) -> Result<(), KeyringUnavailable> {
            let hold = self.hold.lock().unwrap().take();
            if let Some((started, held)) = hold {
                started.notify_one();
                let _ = held.recv();
            }
            *self.stored.lock().unwrap() = Some(token.to_owned());
            Ok(())
        }

        fn delete(&self) -> Result<(), KeyringUnavailable> {
            *self.stored.lock().unwrap() = None;
            Ok(())
        }
    }

    fn store() -> (CredentialStore, Arc<FakeKeyring>) {
        let keyring = Arc::new(FakeKeyring::default());
        (CredentialStore::new(keyring.clone()), keyring)
    }

    #[tokio::test]
    async fn a_saved_refresh_token_is_loaded() {
        let (store, _) = store();
        let generation = store.begin();

        store.save(generation, "refresh".to_owned()).await.unwrap();

        assert_eq!(store.load().await, Ok(Some("refresh".to_owned())));
    }

    #[tokio::test]
    async fn a_rotated_refresh_token_is_persisted() {
        let (store, keyring) = store();
        let persist = store.persist(store.begin());

        persist("rotated");
        store.settled().await;

        assert_eq!(keyring.stored().as_deref(), Some("rotated"));
    }

    #[tokio::test]
    async fn sign_out_removes_the_refresh_token() {
        let (store, keyring) = store();
        store
            .save(store.begin(), "refresh".to_owned())
            .await
            .unwrap();

        store.forget().await.unwrap();

        assert_eq!(keyring.stored(), None);
    }

    #[tokio::test]
    async fn a_refresh_token_rotated_after_sign_out_is_not_written() {
        let (store, keyring) = store();
        let persist = store.persist(store.begin());
        store.forget().await.unwrap();

        persist("rotated");
        store.settled().await;

        assert_eq!(keyring.stored(), None);
    }

    #[tokio::test]
    async fn a_write_under_way_at_sign_out_does_not_survive_it() {
        let (store, keyring) = store();
        let persist = store.persist(store.begin());
        let (started, release) = keyring.hold_next_save();
        persist("rotated");
        started.notified().await;

        let forget = tokio::spawn({
            let store = store.clone();
            async move { store.forget().await }
        });
        tokio::task::yield_now().await;
        release.send(()).unwrap();
        forget.await.unwrap().unwrap();
        store.settled().await;

        assert_eq!(keyring.stored(), None);
    }

    #[tokio::test]
    async fn a_kept_attempt_keeps_its_refresh_token() {
        let (store, keyring) = store();
        let attempt = store.attempt();

        store
            .save(attempt.generation(), "refresh".to_owned())
            .await
            .unwrap();
        attempt.keep();
        store.settled().await;

        assert_eq!(keyring.stored().as_deref(), Some("refresh"));
    }

    #[tokio::test]
    async fn an_abandoned_attempt_writes_no_refresh_token() {
        let (store, keyring) = store();
        let attempt = store.attempt();
        let persist = store.persist(attempt.generation());

        drop(attempt);
        persist("rotated");
        store.settled().await;

        assert_eq!(keyring.stored(), None);
    }

    #[tokio::test]
    async fn a_sign_in_cancelled_while_saving_leaves_no_refresh_token() {
        let (store, keyring) = store();
        let (started, release) = keyring.hold_next_save();
        let sign_in = tokio::spawn({
            let store = store.clone();
            async move {
                let attempt = store.attempt();
                let saved = store.save(attempt.generation(), "refresh".to_owned()).await;
                attempt.keep();
                saved
            }
        });
        started.notified().await;

        sign_in.abort();
        assert!(sign_in.await.unwrap_err().is_cancelled());
        release.send(()).unwrap();
        store.settled().await;

        assert_eq!(keyring.stored(), None);
    }

    #[tokio::test]
    async fn a_new_sign_in_keeps_its_refresh_token_when_an_older_one_is_cancelled() {
        let (store, keyring) = store();
        let (started, release) = keyring.hold_next_save();
        let cancelled = tokio::spawn({
            let store = store.clone();
            async move {
                let attempt = store.attempt();
                let saved = store.save(attempt.generation(), "old".to_owned()).await;
                attempt.keep();
                saved
            }
        });
        started.notified().await;
        cancelled.abort();
        let _ = cancelled.await;

        let attempt = store.attempt();
        let saving = tokio::spawn({
            let store = store.clone();
            let generation = attempt.generation();
            async move { store.save(generation, "new".to_owned()).await }
        });
        tokio::task::yield_now().await;
        release.send(()).unwrap();
        saving.await.unwrap().unwrap();
        attempt.keep();
        store.settled().await;

        assert_eq!(keyring.stored().as_deref(), Some("new"));
    }
}
