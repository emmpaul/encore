//! Optional trace of what reaches `core` and what it asks for, on stderr.
//! Enabled by `ENCORE_LOG=1`. Never shows a Client ID or a token.

use encore_core::{session, shell};

/// Stands in for a Client ID in the trace.
const CLIENT_ID: &str = "<client id>";

/// Writes the trace when `ENCORE_LOG=1`.
pub(crate) struct Trace {
    enabled: bool,
    ticks: u64,
}

impl Trace {
    /// Reads `ENCORE_LOG` once.
    pub(crate) fn from_env() -> Self {
        Self {
            enabled: std::env::var_os("ENCORE_LOG").is_some_and(|value| value == "1"),
            ticks: 0,
        }
    }

    /// Traces a message on its way to `core`; only every 40th tick (10 s), from the first.
    pub(crate) fn message(&mut self, message: &shell::Message) {
        if !self.enabled {
            return;
        }
        if matches!(
            message,
            shell::Message::Playback(encore_core::playback::Message::Tick(_))
        ) {
            self.ticks += 1;
            if self.ticks % 40 != 1 {
                return;
            }
            eprintln!("encore: {} (tick #{})", message_line(message), self.ticks);
            return;
        }
        eprintln!("encore: {}", message_line(message));
    }

    /// Traces an effect `core` asked for.
    pub(crate) fn effect(&self, effect: &shell::Effect) {
        if self.enabled {
            eprintln!("encore: {}", effect_line(effect));
        }
    }
}

/// One line describing `message`.
pub(crate) fn message_line(message: &shell::Message) -> String {
    match message {
        shell::Message::Session(session::Message::ClientIdLoaded(_)) => {
            format!("message Session(ClientIdLoaded({CLIENT_ID}))")
        }
        shell::Message::Session(session::Message::ClientIdChanged(_)) => {
            format!("message Session(ClientIdChanged({CLIENT_ID}))")
        }
        message => format!("message {message:?}"),
    }
}

/// One line describing `effect`.
pub(crate) fn effect_line(effect: &shell::Effect) -> String {
    match effect {
        shell::Effect::Session(session::Effect::SaveClientId(_)) => {
            format!("effect Session(SaveClientId({CLIENT_ID}))")
        }
        shell::Effect::Session(session::Effect::RestoreSession(_)) => {
            format!("effect Session(RestoreSession({CLIENT_ID}))")
        }
        shell::Effect::Session(session::Effect::StartSignIn(_)) => {
            format!("effect Session(StartSignIn({CLIENT_ID}))")
        }
        effect => format!("effect {effect:?}"),
    }
}
