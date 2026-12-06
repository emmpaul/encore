//! Tests of `shell`, through its interface only.

use std::time::{Duration, Instant};

use super::{Effect, Message, State, ViewModel, update, view_model};
use crate::playback::{self, AllowedActions, Content, Playback};
use crate::session::{self, Screen};
use crate::shared::Error;

fn session(message: session::Message) -> Message {
    Message::Session(message)
}

fn playback(message: playback::Message) -> Message {
    Message::Playback(message)
}

fn a_track() -> Playback {
    Playback::Track {
        device: "Kitchen".into(),
        title: "Song".into(),
        artists: vec!["Artist".into()],
        album: "Album".into(),
        duration: Duration::from_secs(200),
        position: Duration::from_secs(10),
        is_playing: true,
        allowed: AllowedActions {
            pause: true,
            resume: true,
            skip_next: true,
            skip_previous: true,
        },
    }
}

/// A state that has launched and found a stored Client ID but no Session.
fn signed_out() -> State {
    let mut state = State::default();
    update(&mut state, session(session::Message::Started));
    update(
        &mut state,
        session(session::Message::ClientIdLoaded("abc123".into())),
    );
    update(&mut state, session(session::Message::NoSessionStored));
    state
}

/// A state whose stored Session was restored at launch.
fn signed_in() -> State {
    let mut state = State::default();
    update(&mut state, session(session::Message::Started));
    update(
        &mut state,
        session(session::Message::ClientIdLoaded("abc123".into())),
    );
    update(&mut state, session(session::Message::SessionRestored));
    state
}

/// A signed-in state that shows a track.
fn showing_a_track(at: Instant) -> State {
    let mut state = signed_in();
    update(
        &mut state,
        playback(playback::Message::PlaybackFetched {
            playback: a_track(),
            at,
        }),
    );
    state
}

fn session_view(state: &State) -> session::ViewModel {
    match view_model(state) {
        ViewModel::Session(view) => view,
        other => panic!("expected the session view, got {other:?}"),
    }
}

fn now_playing_view(state: &State) -> (playback::ViewModel, Option<String>) {
    match view_model(state) {
        ViewModel::NowPlaying { playback, notice } => (playback, notice),
        other => panic!("expected the now-playing view, got {other:?}"),
    }
}

mod composition {
    use super::*;

    #[test]
    fn launch_loads_the_client_id() {
        let mut state = State::default();

        let effects = update(&mut state, session(session::Message::Started));

        assert_eq!(
            effects,
            vec![Effect::Session(session::Effect::LoadClientId)]
        );
        assert_eq!(session_view(&state).screen, Screen::Starting);
    }

    #[test]
    fn the_session_view_model_is_shown_while_signed_out() {
        let state = signed_out();

        let view = session_view(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
    }

    #[test]
    fn the_playback_view_model_is_shown_once_signed_in() {
        let state = showing_a_track(Instant::now());

        let (view, notice) = now_playing_view(&state);
        assert!(matches!(view.content, Content::Track(_)), "{view:?}");
        assert_eq!(notice, None);
    }

    #[test]
    fn reaching_signed_in_starts_playback_fetching() {
        let mut state = State::default();
        update(&mut state, session(session::Message::Started));
        update(
            &mut state,
            session(session::Message::ClientIdLoaded("abc123".into())),
        );

        let effects = update(&mut state, session(session::Message::SessionRestored));

        assert_eq!(
            effects,
            vec![Effect::Playback(playback::Effect::FetchPlayback)]
        );
        let (view, _) = now_playing_view(&state);
        assert_eq!(view.content, Content::Loading);
    }

    #[test]
    fn signing_in_through_the_browser_starts_playback_fetching() {
        let mut state = signed_out();
        update(&mut state, session(session::Message::SignInPressed));

        let effects = update(
            &mut state,
            session(session::Message::SignInSucceeded {
                keyring_unavailable: false,
            }),
        );

        assert_eq!(
            effects,
            vec![Effect::Playback(playback::Effect::FetchPlayback)]
        );
    }

    #[test]
    fn a_session_ended_by_playback_returns_to_the_sign_in_screen_and_resets_playback() {
        let at = Instant::now();
        let mut state = showing_a_track(at);

        let effects = update(
            &mut state,
            playback(playback::Message::FetchFailed {
                error: Error::SessionEnded,
                at: at + Duration::from_secs(1),
            }),
        );

        assert_eq!(
            effects,
            vec![Effect::Session(session::Effect::DiscardCredentials)]
        );
        let view = session_view(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
        let message = view.message.expect("the session-ended message");
        assert!(message.contains("session has ended"), "{message}");

        update(&mut state, session(session::Message::SignInPressed));
        update(
            &mut state,
            session(session::Message::SignInSucceeded {
                keyring_unavailable: false,
            }),
        );
        let (view, _) = now_playing_view(&state);
        assert_eq!(view.content, Content::Loading, "playback was reset");
    }

    #[test]
    fn a_session_ended_during_a_command_returns_to_the_sign_in_screen() {
        let at = Instant::now();
        let mut state = showing_a_track(at);
        update(&mut state, playback(playback::Message::PlayPausePressed));

        let effects = update(
            &mut state,
            playback(playback::Message::CommandFailed {
                error: Error::SessionEnded,
                at: at + Duration::from_secs(1),
            }),
        );

        assert_eq!(
            effects,
            vec![Effect::Session(session::Effect::DiscardCredentials)]
        );
        assert_eq!(session_view(&state).screen, Screen::SignIn);
    }

    #[test]
    fn sign_out_resets_playback() {
        let mut state = showing_a_track(Instant::now());

        let effects = update(&mut state, session(session::Message::SignOutPressed));
        assert_eq!(effects, vec![Effect::Session(session::Effect::SignOut)]);
        update(&mut state, session(session::Message::SignedOut));

        let view = session_view(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");

        update(&mut state, session(session::Message::SignInPressed));
        update(
            &mut state,
            session(session::Message::SignInSucceeded {
                keyring_unavailable: false,
            }),
        );
        let (view, _) = now_playing_view(&state);
        assert_eq!(view.content, Content::Loading, "playback was reset");
    }

    #[test]
    fn the_keyring_warning_is_shown_on_the_now_playing_screen() {
        let mut state = signed_out();
        update(&mut state, session(session::Message::SignInPressed));

        update(
            &mut state,
            session(session::Message::SignInSucceeded {
                keyring_unavailable: true,
            }),
        );

        let (_, notice) = now_playing_view(&state);
        let notice = notice.expect("the keyring warning");
        assert!(
            notice.contains("sign in again at the next launch"),
            "{notice}"
        );
    }
}

mod messages_out_of_turn {
    use super::*;

    #[test]
    fn playback_messages_are_dropped_while_signed_out() {
        let at = Instant::now();
        let mut state = signed_out();

        let tick = update(&mut state, playback(playback::Message::Tick(at)));
        let fetched = update(
            &mut state,
            playback(playback::Message::PlaybackFetched {
                playback: a_track(),
                at,
            }),
        );

        assert!(tick.is_empty());
        assert!(fetched.is_empty());
        assert_eq!(session_view(&state).screen, Screen::SignIn);
    }

    #[test]
    fn a_playback_result_arriving_after_sign_out_shows_nothing_later() {
        let at = Instant::now();
        let mut state = signed_in();
        update(&mut state, session(session::Message::SignOutPressed));
        update(&mut state, session(session::Message::SignedOut));

        update(
            &mut state,
            playback(playback::Message::PlaybackFetched {
                playback: a_track(),
                at,
            }),
        );
        update(&mut state, session(session::Message::SignInPressed));
        update(
            &mut state,
            session(session::Message::SignInSucceeded {
                keyring_unavailable: false,
            }),
        );

        let (view, _) = now_playing_view(&state);
        assert_eq!(view.content, Content::Loading);
    }

    #[test]
    fn a_window_hidden_while_signed_out_is_remembered_when_playback_starts() {
        let mut state = signed_out();
        update(
            &mut state,
            playback(playback::Message::WindowVisibilityChanged(false)),
        );
        update(&mut state, session(session::Message::SignInPressed));

        let effects = update(
            &mut state,
            session(session::Message::SignInSucceeded {
                keyring_unavailable: false,
            }),
        );
        assert!(effects.is_empty(), "no fetch while hidden: {effects:?}");

        let effects = update(
            &mut state,
            playback(playback::Message::WindowVisibilityChanged(true)),
        );
        assert_eq!(
            effects,
            vec![Effect::Playback(playback::Effect::FetchPlayback)]
        );
    }

    #[test]
    fn cancelling_a_sign_in_aborts_the_sign_in_task() {
        let mut state = signed_out();
        update(&mut state, session(session::Message::SignInPressed));

        let effects = update(&mut state, session(session::Message::CancelPressed));

        assert_eq!(effects, vec![Effect::AbortSignIn]);
        assert_eq!(session_view(&state).screen, Screen::SignIn);
    }

    #[test]
    fn a_sign_in_result_arriving_when_not_waiting_for_the_browser_is_dropped() {
        let mut state = signed_out();
        update(&mut state, session(session::Message::SignInPressed));
        update(&mut state, session(session::Message::CancelPressed));

        let succeeded = update(
            &mut state,
            session(session::Message::SignInSucceeded {
                keyring_unavailable: false,
            }),
        );
        let failed = update(
            &mut state,
            session(session::Message::SignInFailed(Error::AccessDenied)),
        );

        assert!(succeeded.is_empty());
        assert!(failed.is_empty());
        let view = session_view(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.message, None);
    }
}

/// Runs a future to completion on the current thread. The fakes answer at once,
/// so no real waker is needed.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
    }
}

/// A call made on a fake port.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    LoadClientId,
    SaveClientId(String),
    RestoreSession(String),
    StartSignIn(String),
    SignOut,
    FetchPlayback,
    SendCommand(playback::Command),
}

/// In-memory `session::Port`: answers with what it was set up with and records each call.
struct FakeSession {
    calls: std::cell::RefCell<Vec<Call>>,
    client_id: std::cell::RefCell<Option<String>>,
    stored_session: Result<bool, Error>,
    sign_in: Result<session::SignInOutcome, Error>,
}

impl Default for FakeSession {
    fn default() -> Self {
        Self {
            calls: Default::default(),
            client_id: Default::default(),
            stored_session: Ok(false),
            sign_in: Ok(session::SignInOutcome {
                keyring_unavailable: false,
            }),
        }
    }
}

impl session::Port for FakeSession {
    fn load_client_id(&self) -> impl Future<Output = Option<String>> + Send {
        self.calls.borrow_mut().push(Call::LoadClientId);
        std::future::ready(self.client_id.borrow().clone())
    }

    fn save_client_id(&self, client_id: &str) -> impl Future<Output = ()> + Send {
        self.calls
            .borrow_mut()
            .push(Call::SaveClientId(client_id.into()));
        *self.client_id.borrow_mut() = Some(client_id.into());
        std::future::ready(())
    }

    fn restore_session(&self, client_id: &str) -> impl Future<Output = Result<bool, Error>> + Send {
        self.calls
            .borrow_mut()
            .push(Call::RestoreSession(client_id.into()));
        std::future::ready(self.stored_session.clone())
    }

    fn start_sign_in(
        &self,
        client_id: &str,
    ) -> impl Future<Output = Result<session::SignInOutcome, Error>> + Send {
        self.calls
            .borrow_mut()
            .push(Call::StartSignIn(client_id.into()));
        std::future::ready(self.sign_in.clone())
    }

    fn sign_out(&self) -> impl Future<Output = ()> + Send {
        self.calls.borrow_mut().push(Call::SignOut);
        std::future::ready(())
    }
}

/// In-memory `playback::Port`: answers with what it was set up with and records each call.
struct FakePlayback {
    calls: std::cell::RefCell<Vec<Call>>,
    playback: std::cell::RefCell<Result<Playback, Error>>,
    command: std::cell::RefCell<Result<(), Error>>,
}

impl Default for FakePlayback {
    fn default() -> Self {
        Self {
            calls: Default::default(),
            playback: std::cell::RefCell::new(Ok(Playback::NoActiveDevice)),
            command: std::cell::RefCell::new(Ok(())),
        }
    }
}

impl playback::Port for FakePlayback {
    fn fetch_playback(&self) -> impl Future<Output = Result<Playback, Error>> + Send {
        self.calls.borrow_mut().push(Call::FetchPlayback);
        std::future::ready(self.playback.borrow().clone())
    }

    fn send_command(
        &self,
        command: playback::Command,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        self.calls.borrow_mut().push(Call::SendCommand(command));
        std::future::ready(self.command.borrow().clone())
    }
}

mod run_effect {
    use super::*;
    use crate::shell::run_effect;

    /// Runs `effect` against the fakes with a clock stopped at `at`.
    fn run(
        effect: Effect,
        session_port: &FakeSession,
        playback_port: &FakePlayback,
        at: Instant,
    ) -> Option<Message> {
        block_on(run_effect(effect, session_port, playback_port, move || at))
    }

    pub(super) fn calls(session_port: &FakeSession, playback_port: &FakePlayback) -> Vec<Call> {
        let mut calls = session_port.calls.borrow().clone();
        calls.extend(playback_port.calls.borrow().iter().cloned());
        calls
    }

    #[test]
    fn load_client_id_reports_a_stored_client_id() {
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());
        *session_port.client_id.borrow_mut() = Some("abc123".into());

        let message = run(
            Effect::Session(session::Effect::LoadClientId),
            &session_port,
            &playback_port,
            Instant::now(),
        );

        assert_eq!(
            message,
            Some(session(session::Message::ClientIdLoaded("abc123".into())))
        );
        assert_eq!(
            calls(&session_port, &playback_port),
            vec![Call::LoadClientId]
        );
    }

    #[test]
    fn load_client_id_reports_an_absent_client_id() {
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());

        let message = run(
            Effect::Session(session::Effect::LoadClientId),
            &session_port,
            &playback_port,
            Instant::now(),
        );

        assert_eq!(message, Some(session(session::Message::ClientIdAbsent)));
    }

    #[test]
    fn save_client_id_stores_it_and_reports_nothing() {
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());

        let message = run(
            Effect::Session(session::Effect::SaveClientId("abc123".into())),
            &session_port,
            &playback_port,
            Instant::now(),
        );

        assert_eq!(message, None);
        assert_eq!(
            calls(&session_port, &playback_port),
            vec![Call::SaveClientId("abc123".into())]
        );
    }

    #[test]
    fn restore_session_reports_each_outcome() {
        let cases = [
            (Ok(true), session::Message::SessionRestored),
            (Ok(false), session::Message::NoSessionStored),
            (
                Err(Error::SessionEnded),
                session::Message::SessionRestoreFailed(Error::SessionEnded),
            ),
            (
                Err(Error::Unreachable),
                session::Message::SessionRestoreFailed(Error::Unreachable),
            ),
        ];
        for (outcome, expected) in cases {
            let session_port = FakeSession {
                stored_session: outcome,
                ..FakeSession::default()
            };
            let playback_port = FakePlayback::default();

            let message = run(
                Effect::Session(session::Effect::RestoreSession("abc123".into())),
                &session_port,
                &playback_port,
                Instant::now(),
            );

            assert_eq!(message, Some(session(expected)));
            assert_eq!(
                calls(&session_port, &playback_port),
                vec![Call::RestoreSession("abc123".into())]
            );
        }
    }

    #[test]
    fn start_sign_in_reports_each_outcome() {
        let cases = [
            (
                Ok(session::SignInOutcome {
                    keyring_unavailable: false,
                }),
                session::Message::SignInSucceeded {
                    keyring_unavailable: false,
                },
            ),
            (
                Ok(session::SignInOutcome {
                    keyring_unavailable: true,
                }),
                session::Message::SignInSucceeded {
                    keyring_unavailable: true,
                },
            ),
            (
                Err(Error::AddressInUse),
                session::Message::SignInFailed(Error::AddressInUse),
            ),
        ];
        for (outcome, expected) in cases {
            let session_port = FakeSession {
                sign_in: outcome,
                ..FakeSession::default()
            };
            let playback_port = FakePlayback::default();

            let message = run(
                Effect::Session(session::Effect::StartSignIn("abc123".into())),
                &session_port,
                &playback_port,
                Instant::now(),
            );

            assert_eq!(message, Some(session(expected)));
            assert_eq!(
                calls(&session_port, &playback_port),
                vec![Call::StartSignIn("abc123".into())]
            );
        }
    }

    #[test]
    fn sign_out_always_reports_signed_out() {
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());

        let message = run(
            Effect::Session(session::Effect::SignOut),
            &session_port,
            &playback_port,
            Instant::now(),
        );

        assert_eq!(message, Some(session(session::Message::SignedOut)));
        assert_eq!(calls(&session_port, &playback_port), vec![Call::SignOut]);
    }

    #[test]
    fn discard_credentials_signs_out_and_reports_nothing() {
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());

        let message = run(
            Effect::Session(session::Effect::DiscardCredentials),
            &session_port,
            &playback_port,
            Instant::now(),
        );

        assert_eq!(message, None);
        assert_eq!(calls(&session_port, &playback_port), vec![Call::SignOut]);
    }

    #[test]
    fn abort_sign_in_calls_no_port() {
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());

        let message = run(
            Effect::AbortSignIn,
            &session_port,
            &playback_port,
            Instant::now(),
        );

        assert_eq!(message, None);
        assert!(calls(&session_port, &playback_port).is_empty());
    }

    #[test]
    fn fetch_playback_reports_the_playback_with_the_clock_instant() {
        let at = Instant::now();
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());
        *playback_port.playback.borrow_mut() = Ok(a_track());

        let message = run(
            Effect::Playback(playback::Effect::FetchPlayback),
            &session_port,
            &playback_port,
            at,
        );

        assert_eq!(
            message,
            Some(playback(playback::Message::PlaybackFetched {
                playback: a_track(),
                at,
            }))
        );
        assert_eq!(
            calls(&session_port, &playback_port),
            vec![Call::FetchPlayback]
        );
    }

    #[test]
    fn fetch_playback_reports_a_failure_with_the_clock_instant() {
        let at = Instant::now();
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());
        *playback_port.playback.borrow_mut() = Err(Error::Unreachable);

        let message = run(
            Effect::Playback(playback::Effect::FetchPlayback),
            &session_port,
            &playback_port,
            at,
        );

        assert_eq!(
            message,
            Some(playback(playback::Message::FetchFailed {
                error: Error::Unreachable,
                at,
            }))
        );
    }

    #[test]
    fn send_command_reports_success_with_the_clock_instant() {
        let at = Instant::now();
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());

        let message = run(
            Effect::Playback(playback::Effect::SendCommand(playback::Command::Pause)),
            &session_port,
            &playback_port,
            at,
        );

        assert_eq!(
            message,
            Some(playback(playback::Message::CommandSucceeded { at }))
        );
        assert_eq!(
            calls(&session_port, &playback_port),
            vec![Call::SendCommand(playback::Command::Pause)]
        );
    }

    #[test]
    fn send_command_reports_a_failure_with_the_clock_instant() {
        let at = Instant::now();
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());
        *playback_port.command.borrow_mut() = Err(Error::PremiumRequired);

        let message = run(
            Effect::Playback(playback::Effect::SendCommand(playback::Command::Next)),
            &session_port,
            &playback_port,
            at,
        );

        assert_eq!(
            message,
            Some(playback(playback::Message::CommandFailed {
                error: Error::PremiumRequired,
                at,
            }))
        );
    }

    #[test]
    fn the_clock_is_read_after_the_port_answers() {
        let (session_port, playback_port) = (FakeSession::default(), FakePlayback::default());
        let clock_reads_before_the_call = std::cell::Cell::new(0);
        let clock = || {
            if playback_port.calls.borrow().is_empty() {
                clock_reads_before_the_call.set(clock_reads_before_the_call.get() + 1);
            }
            Instant::now()
        };

        block_on(run_effect(
            Effect::Playback(playback::Effect::FetchPlayback),
            &session_port,
            &playback_port,
            clock,
        ));

        assert_eq!(clock_reads_before_the_call.get(), 0);
    }
}

/// `app` runs `run_effect` on a multi-threaded executor: its future must be `Send`
/// whenever the ports and the clock can be shared between threads.
#[test]
fn run_effect_is_send_when_the_ports_are_sync() {
    struct SyncPorts;
    impl session::Port for SyncPorts {
        async fn load_client_id(&self) -> Option<String> {
            None
        }
        async fn save_client_id(&self, _: &str) {}
        async fn restore_session(&self, _: &str) -> Result<bool, Error> {
            Ok(false)
        }
        async fn start_sign_in(&self, _: &str) -> Result<session::SignInOutcome, Error> {
            Err(Error::Other)
        }
        async fn sign_out(&self) {}
    }
    impl playback::Port for SyncPorts {
        async fn fetch_playback(&self) -> Result<Playback, Error> {
            Ok(Playback::NoActiveDevice)
        }
        async fn send_command(&self, _: playback::Command) -> Result<(), Error> {
            Ok(())
        }
    }
    fn assert_send<T: Send>(value: T) -> T {
        value
    }

    let future = assert_send(super::run_effect(
        Effect::Session(session::Effect::LoadClientId),
        &SyncPorts,
        &SyncPorts,
        Instant::now,
    ));

    assert_eq!(
        block_on(future),
        Some(session(session::Message::ClientIdAbsent))
    );
}

/// Journeys: `update` and `run_effect` looped against the fakes, as `app` will loop them.
mod journeys {
    use super::run_effect::calls;
    use super::*;
    use crate::playback::PlayPauseAction;
    use crate::shell::run_effect;

    /// Sends `message`, then carries out every effect and feeds back every outcome
    /// until nothing is left to do. The clock is stopped at `at`.
    fn drive(
        state: &mut State,
        message: Message,
        session_port: &FakeSession,
        playback_port: &FakePlayback,
        at: Instant,
    ) {
        let mut pending = vec![message];
        while let Some(message) = pending.pop() {
            for effect in update(state, message) {
                if let Some(outcome) =
                    block_on(run_effect(effect, session_port, playback_port, || at))
                {
                    pending.push(outcome);
                }
            }
        }
    }

    fn shown_title(state: &State) -> Option<String> {
        match now_playing_view(state).0.content {
            Content::Track(track) => Some(track.title),
            _ => None,
        }
    }

    #[test]
    fn first_launch_to_now_playing() {
        let at = Instant::now();
        let session_port = FakeSession::default();
        let playback_port = FakePlayback::default();
        *playback_port.playback.borrow_mut() = Ok(a_track());
        let mut state = State::default();

        drive(
            &mut state,
            session(session::Message::Started),
            &session_port,
            &playback_port,
            at,
        );
        assert_eq!(session_view(&state).screen, Screen::FirstRun);

        drive(
            &mut state,
            session(session::Message::ClientIdChanged(" abc123 ".into())),
            &session_port,
            &playback_port,
            at,
        );
        drive(
            &mut state,
            session(session::Message::SignInPressed),
            &session_port,
            &playback_port,
            at,
        );

        assert_eq!(shown_title(&state), Some("Song".into()));
        assert_eq!(*session_port.client_id.borrow(), Some("abc123".into()));
        assert_eq!(
            calls(&session_port, &playback_port),
            vec![
                Call::LoadClientId,
                Call::SaveClientId("abc123".into()),
                Call::StartSignIn("abc123".into()),
                Call::FetchPlayback,
            ]
        );
    }

    #[test]
    fn relaunch_with_a_stored_session() {
        let at = Instant::now();
        let session_port = FakeSession {
            stored_session: Ok(true),
            ..FakeSession::default()
        };
        *session_port.client_id.borrow_mut() = Some("abc123".into());
        let playback_port = FakePlayback::default();
        *playback_port.playback.borrow_mut() = Ok(a_track());
        let mut state = State::default();

        drive(
            &mut state,
            session(session::Message::Started),
            &session_port,
            &playback_port,
            at,
        );

        assert_eq!(shown_title(&state), Some("Song".into()));
        assert_eq!(
            calls(&session_port, &playback_port),
            vec![
                Call::LoadClientId,
                Call::RestoreSession("abc123".into()),
                Call::FetchPlayback,
            ]
        );
    }

    #[test]
    fn pause_then_failure_for_lack_of_premium() {
        let at = Instant::now();
        let session_port = FakeSession {
            stored_session: Ok(true),
            ..FakeSession::default()
        };
        *session_port.client_id.borrow_mut() = Some("abc123".into());
        let playback_port = FakePlayback::default();
        *playback_port.playback.borrow_mut() = Ok(a_track());
        *playback_port.command.borrow_mut() = Err(Error::PremiumRequired);
        let mut state = State::default();
        drive(
            &mut state,
            session(session::Message::Started),
            &session_port,
            &playback_port,
            at,
        );
        assert_eq!(
            now_playing_view(&state).0.controls.play_pause,
            PlayPauseAction::Pause
        );

        let later = at + Duration::from_secs(2);
        drive(
            &mut state,
            playback(playback::Message::Tick(later)),
            &session_port,
            &playback_port,
            later,
        );
        drive(
            &mut state,
            playback(playback::Message::PlayPausePressed),
            &session_port,
            &playback_port,
            later,
        );

        let (view, _) = now_playing_view(&state);
        let error = view.error.expect("the command failure");
        assert!(error.contains("Premium"), "{error}");
        assert_eq!(
            view.controls.play_pause,
            PlayPauseAction::Pause,
            "still playing"
        );
        assert!(
            calls(&session_port, &playback_port).ends_with(&[
                Call::SendCommand(playback::Command::Pause),
                Call::FetchPlayback
            ]),
            "{:?}",
            calls(&session_port, &playback_port)
        );
    }
}
