//! Composes the domains into one application state. The only module that knows all of them.
//!
//! Interface: [`State`], [`Message`], [`Effect`], [`update`], [`view_model`].
//! At launch, `app` sends `Message::Session(session::Message::Started)` once.

use std::time::Instant;

use crate::playback;
use crate::session::{self, Screen};

/// The whole application's state.
#[derive(Debug)]
pub struct State {
    session: session::State,
    playback: playback::State,
    /// Whether the window is visible, remembered while playback is not running.
    visible: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            session: session::State::default(),
            playback: playback::State::new(),
            visible: true,
        }
    }
}

/// What can happen to the application, addressed to the domain it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Session(session::Message),
    Playback(playback::Message),
}

/// What the application needs done outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Carried out by [`run_effect`] through `session::Port`.
    /// `StartSignIn` must run as a task that [`Effect::AbortSignIn`] can abort.
    Session(session::Effect),
    /// Carried out by [`run_effect`] through `playback::Port`.
    /// Never `playback::Effect::SessionEnded`, which `shell` handles itself.
    Playback(playback::Effect),
    /// Abort the task running `Effect::Session(StartSignIn)`: dropping it stops
    /// listening on the redirect URI. Not a port call.
    AbortSignIn,
}

/// Everything the GUI may show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewModel {
    /// Signed out, starting or signing in: the session's screens.
    Session(session::ViewModel),
    /// Signed in: the now-playing screen, which also offers signing out.
    NowPlaying {
        playback: playback::ViewModel,
        /// A message from the session to show alongside, such as the keyring warning.
        notice: Option<String>,
    },
}

/// The only way the application's state changes.
pub fn update(state: &mut State, message: Message) -> Vec<Effect> {
    match message {
        Message::Session(message) => update_session(state, message),
        Message::Playback(message) => update_playback(state, message),
    }
}

fn update_session(state: &mut State, message: session::Message) -> Vec<Effect> {
    let before = session::view_model(&state.session).screen;
    let mut effects: Vec<Effect> = session::update(&mut state.session, message)
        .into_iter()
        .map(|effect| match effect {
            session::Effect::CancelSignIn => Effect::AbortSignIn,
            effect => Effect::Session(effect),
        })
        .collect();

    let after = session::view_model(&state.session).screen;
    if before != Screen::SignedIn && after == Screen::SignedIn {
        state.playback = playback::State::new();
        let started = playback::update(
            &mut state.playback,
            playback::Message::WindowVisibilityChanged(state.visible),
        );
        effects.extend(route_playback(state, started));
    } else if before == Screen::SignedIn && after != Screen::SignedIn {
        state.playback = playback::State::new();
    }
    effects
}

fn update_playback(state: &mut State, message: playback::Message) -> Vec<Effect> {
    if let playback::Message::WindowVisibilityChanged(visible) = message {
        state.visible = visible;
    }
    if !signed_in(state) {
        return Vec::new();
    }
    let effects = playback::update(&mut state.playback, message);
    route_playback(state, effects)
}

/// Passes playback's effects outside, except `SessionEnded`, which goes to `session`.
fn route_playback(state: &mut State, effects: Vec<playback::Effect>) -> Vec<Effect> {
    let mut routed = Vec::new();
    for effect in effects {
        match effect {
            playback::Effect::SessionEnded => {
                routed.extend(update_session(state, session::Message::SessionEnded));
            }
            effect => routed.push(Effect::Playback(effect)),
        }
    }
    routed
}

fn signed_in(state: &State) -> bool {
    session::view_model(&state.session).screen == Screen::SignedIn
}

/// Everything the GUI may show.
pub fn view_model(state: &State) -> ViewModel {
    let session = session::view_model(&state.session);
    if session.screen == Screen::SignedIn {
        ViewModel::NowPlaying {
            playback: playback::view_model(&state.playback),
            notice: session.message,
        }
    } else {
        ViewModel::Session(session)
    }
}

/// Carries out `effect` through the port of the domain it belongs to, and returns the
/// outcome as that domain's message, if it has one.
///
/// `now` is the clock: it is read once the port has answered, to date the outcome.
/// `app` passes `Instant::now`; tests pass a fake.
pub async fn run_effect<S, P>(
    effect: Effect,
    session_port: &S,
    playback_port: &P,
    now: impl Fn() -> Instant,
) -> Option<Message>
where
    S: session::Port,
    P: playback::Port,
{
    match effect {
        Effect::Session(effect) => run_session_effect(effect, session_port)
            .await
            .map(Message::Session),
        Effect::Playback(effect) => run_playback_effect(effect, playback_port, now)
            .await
            .map(Message::Playback),
        Effect::AbortSignIn => None,
    }
}

async fn run_session_effect(
    effect: session::Effect,
    port: &impl session::Port,
) -> Option<session::Message> {
    match effect {
        session::Effect::LoadClientId => Some(match port.load_client_id().await {
            Some(client_id) => session::Message::ClientIdLoaded(client_id),
            None => session::Message::ClientIdAbsent,
        }),
        session::Effect::SaveClientId(client_id) => {
            port.save_client_id(&client_id).await;
            None
        }
        session::Effect::RestoreSession(client_id) => {
            Some(match port.restore_session(&client_id).await {
                Ok(true) => session::Message::SessionRestored,
                Ok(false) => session::Message::NoSessionStored,
                Err(error) => session::Message::SessionRestoreFailed(error),
            })
        }
        session::Effect::StartSignIn(client_id) => {
            Some(match port.start_sign_in(&client_id).await {
                Ok(outcome) => session::Message::SignInSucceeded {
                    keyring_unavailable: outcome.keyring_unavailable,
                },
                Err(error) => session::Message::SignInFailed(error),
            })
        }
        // `update` turns it into `Effect::AbortSignIn`; nothing to call.
        session::Effect::CancelSignIn => None,
        session::Effect::SignOut => {
            port.sign_out().await;
            Some(session::Message::SignedOut)
        }
        session::Effect::DiscardCredentials => {
            port.sign_out().await;
            None
        }
    }
}

async fn run_playback_effect(
    effect: playback::Effect,
    port: &impl playback::Port,
    now: impl Fn() -> Instant,
) -> Option<playback::Message> {
    match effect {
        playback::Effect::FetchPlayback => {
            let result = port.fetch_playback().await;
            let at = now();
            Some(match result {
                Ok(playback) => playback::Message::PlaybackFetched { playback, at },
                Err(error) => playback::Message::FetchFailed { error, at },
            })
        }
        playback::Effect::SendCommand(command) => {
            let result = port.send_command(command).await;
            let at = now();
            Some(match result {
                Ok(()) => playback::Message::CommandSucceeded { at },
                Err(error) => playback::Message::CommandFailed { error, at },
            })
        }
        // `update` hands it to `session`; it never leaves `shell`.
        playback::Effect::SessionEnded => None,
    }
}

#[cfg(test)]
mod tests;
