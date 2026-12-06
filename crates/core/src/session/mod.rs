//! Domain `session`: the Client ID, signing in and out, keeping the Session.

use crate::shared::Error;

/// The redirect URI the user registers in the Spotify Developer Dashboard.
const REDIRECT_URI: &str = "http://127.0.0.1:8898/callback";

/// Shown while signed in when the credentials could not be stored in the keyring.
const KEYRING_UNAVAILABLE: &str = "The system keyring could not be used, so Encore could not \
    remember your sign-in. You will have to sign in again at the next launch.";

/// Everything the domain remembers.
#[derive(Debug, Default)]
pub struct State {
    screen: Screen,
    client_id: String,
    message: Option<String>,
}

/// What can happen to the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The application has started.
    Started,
    /// A stored Client ID was found.
    ClientIdLoaded(String),
    /// No Client ID is stored.
    ClientIdAbsent,
    /// No Session is stored: the user is signed out.
    NoSessionStored,
    /// The user edited the Client ID field.
    ClientIdChanged(String),
    /// The user asked to sign in.
    SignInPressed,
    /// The user cancelled a sign-in that is waiting for the browser.
    CancelPressed,
    /// Sign-in completed. `keyring_unavailable` is set when the credentials
    /// could not be stored, so the Session will not survive a restart.
    SignInSucceeded { keyring_unavailable: bool },
    /// Sign-in did not complete.
    SignInFailed(Error),
    /// The stored Session was restored: the user is signed in.
    SessionRestored,
    /// The stored Session could not be restored.
    SessionRestoreFailed(Error),
    /// Spotify refused the credentials while the user was signed in.
    SessionEnded,
    /// The user asked to sign out.
    SignOutPressed,
    /// The stored credentials were removed: the user is signed out.
    SignedOut,
}

/// What the session needs done outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Look for a stored Client ID.
    LoadClientId,
    /// Restore the stored Session, if any, for this Client ID.
    RestoreSession(String),
    /// Store this Client ID for later launches.
    SaveClientId(String),
    /// Start signing in through the system browser with this Client ID.
    StartSignIn(String),
    /// Stop the sign-in in progress and stop listening on the redirect URI.
    CancelSignIn,
    /// Forget the Session and remove the stored credentials, keeping the Client ID.
    SignOut,
    /// Remove the stored credentials because Spotify refused them, keeping the Client ID.
    /// Its outcome is not reported back.
    DiscardCredentials,
}

/// Which screen of the session is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Screen {
    /// The application is starting and does not know yet whether a Client ID or a Session is stored.
    #[default]
    Starting,
    /// No Client ID is stored: ask for one.
    FirstRun,
    /// A Client ID is known and the user is signed out.
    SignIn,
    /// Sign-in was started and the browser's result has not arrived yet.
    WaitingForBrowser,
    /// The user is signed in.
    SignedIn,
}

/// Everything the GUI may show about the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewModel {
    pub screen: Screen,
    /// The content of the Client ID field.
    pub client_id: String,
    /// The redirect URI to register in the Spotify Developer Dashboard.
    pub redirect_uri: &'static str,
    pub sign_in_enabled: bool,
    pub cancel_enabled: bool,
    /// A message for the user, if any.
    pub message: Option<String>,
}

/// The only way the session's state changes.
pub fn update(state: &mut State, message: Message) -> Vec<Effect> {
    let is_sign_in_result = matches!(
        message,
        Message::SignInSucceeded { .. } | Message::SignInFailed(_)
    );
    if is_sign_in_result && state.screen != Screen::WaitingForBrowser {
        // A late result, for example after the user cancelled.
        return Vec::new();
    }
    match message {
        Message::Started => vec![Effect::LoadClientId],
        Message::ClientIdLoaded(client_id) => {
            state.client_id.clone_from(&client_id);
            vec![Effect::RestoreSession(client_id)]
        }
        Message::ClientIdAbsent => {
            state.screen = Screen::FirstRun;
            Vec::new()
        }
        Message::NoSessionStored => {
            state.screen = Screen::SignIn;
            Vec::new()
        }
        Message::ClientIdChanged(client_id) => {
            state.client_id = client_id;
            Vec::new()
        }
        Message::SignInPressed => {
            if !view_model(state).sign_in_enabled {
                return Vec::new();
            }
            let client_id = state.client_id.trim().to_owned();
            state.client_id.clone_from(&client_id);
            state.screen = Screen::WaitingForBrowser;
            state.message = None;
            vec![
                Effect::SaveClientId(client_id.clone()),
                Effect::StartSignIn(client_id),
            ]
        }
        Message::CancelPressed => {
            if state.screen != Screen::WaitingForBrowser {
                return Vec::new();
            }
            state.screen = Screen::SignIn;
            vec![Effect::CancelSignIn]
        }
        Message::SignInSucceeded {
            keyring_unavailable,
        } => {
            state.screen = Screen::SignedIn;
            state.message = keyring_unavailable.then(|| KEYRING_UNAVAILABLE.to_owned());
            Vec::new()
        }
        Message::SessionRestored => {
            state.screen = Screen::SignedIn;
            state.message = None;
            Vec::new()
        }
        Message::SessionRestoreFailed(Error::SessionEnded) | Message::SessionEnded => {
            state.screen = Screen::SignIn;
            state.message = Some(describe(&Error::SessionEnded));
            vec![Effect::DiscardCredentials]
        }
        Message::SignInFailed(error) | Message::SessionRestoreFailed(error) => {
            state.screen = Screen::SignIn;
            state.message = Some(describe(&error));
            Vec::new()
        }
        Message::SignOutPressed => vec![Effect::SignOut],
        Message::SignedOut => {
            state.screen = Screen::SignIn;
            state.message = None;
            Vec::new()
        }
    }
}

/// The message naming why the user is signed out.
fn describe(error: &Error) -> String {
    match error {
        Error::AccessDenied => "Access was denied in the browser.".to_owned(),
        Error::ClientRejected => format!(
            "Spotify rejected the sign-in. Check the Client ID, and that {REDIRECT_URI} \
             is registered as a redirect URI of your app in the Spotify Developer Dashboard."
        ),
        Error::AddressInUse => "The address 127.0.0.1:8898 of the redirect URI is in use \
             by another program. Close it and try again."
            .to_owned(),
        Error::SessionEnded => "Your session has ended. Sign in again.".to_owned(),
        Error::Unreachable => {
            "Spotify could not be reached. Check your network connection and try again.".to_owned()
        }
        _ => "Sign-in failed. Try again.".to_owned(),
    }
}

/// Everything the GUI may show about the session.
pub fn view_model(state: &State) -> ViewModel {
    let editing = matches!(state.screen, Screen::FirstRun | Screen::SignIn);
    ViewModel {
        screen: state.screen,
        client_id: if state.screen == Screen::Starting {
            String::new()
        } else {
            state.client_id.clone()
        },
        redirect_uri: REDIRECT_URI,
        sign_in_enabled: editing && !state.client_id.trim().is_empty(),
        cancel_enabled: state.screen == Screen::WaitingForBrowser,
        message: state.message.clone(),
    }
}

/// What a completed sign-in reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInOutcome {
    /// The credentials could not be written to the system keyring.
    pub keyring_unavailable: bool,
}

/// What the outside must provide to carry out the session's effects.
///
/// Implemented by the real adapter in `encore-spotify` and by a fake in `core`'s tests.
/// Futures are `Send` so that `app` can run them on its executor.
pub trait Port {
    /// The stored Client ID, if any.
    fn load_client_id(&self) -> impl Future<Output = Option<String>> + Send;

    /// Stores the Client ID for later launches.
    fn save_client_id(&self, client_id: &str) -> impl Future<Output = ()> + Send;

    /// Restores the stored Session for this Client ID: `Ok(false)` when none is stored.
    fn restore_session(&self, client_id: &str) -> impl Future<Output = Result<bool, Error>> + Send;

    /// Signs in through the system browser and waits for its result. Cancelled by
    /// dropping the future, which must stop listening on the redirect URI.
    fn start_sign_in(
        &self,
        client_id: &str,
    ) -> impl Future<Output = Result<SignInOutcome, Error>> + Send;

    /// Forgets the Session and removes the stored credentials, keeping the Client ID.
    fn sign_out(&self) -> impl Future<Output = ()> + Send;
}

#[cfg(test)]
mod tests;
