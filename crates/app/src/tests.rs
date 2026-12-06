use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use encore_core::playback::{self, Command, Playback};
use encore_core::session::{self, Screen, SignInOutcome};
use encore_core::shared::Error;
use encore_core::shell;
use futures::StreamExt;
use futures::executor::{LocalPool, block_on};
use futures::task::LocalSpawnExt;
use iced::Task;
use iced_runtime::Action;

use crate::{App, trace};

/// Sets its flag when dropped: shows that a port's future was dropped.
struct DropFlag(Arc<AtomicBool>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct FakeSession {
    client_id: Option<String>,
    saved: AtomicUsize,
    restores: AtomicUsize,
    sign_in_dropped: Arc<AtomicBool>,
}

impl session::Port for FakeSession {
    async fn load_client_id(&self) -> Option<String> {
        self.client_id.clone()
    }

    async fn save_client_id(&self, _client_id: &str) {
        self.saved.fetch_add(1, Ordering::SeqCst);
    }

    async fn restore_session(&self, _client_id: &str) -> Result<bool, Error> {
        self.restores.fetch_add(1, Ordering::SeqCst);
        Ok(false)
    }

    async fn start_sign_in(&self, _client_id: &str) -> Result<SignInOutcome, Error> {
        let _flag = DropFlag(Arc::clone(&self.sign_in_dropped));
        std::future::pending::<()>().await;
        unreachable!("the fake sign-in never completes")
    }

    async fn sign_out(&self) {}
}

#[derive(Default)]
struct FakePlayback;

impl playback::Port for FakePlayback {
    async fn fetch_playback(&self) -> Result<Playback, Error> {
        Err(Error::Unreachable)
    }

    async fn send_command(&self, _command: Command) -> Result<(), Error> {
        Ok(())
    }
}

/// Runs `task` to completion and returns the messages it produced.
fn outputs(task: Task<shell::Message>) -> Vec<shell::Message> {
    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    block_on(
        stream
            .filter_map(|action| async move {
                match action {
                    Action::Output(message) => Some(message),
                    _ => None,
                }
            })
            .collect(),
    )
}

fn app(session: FakeSession) -> (App<FakeSession, FakePlayback>, Task<shell::Message>) {
    App::new(session, FakePlayback)
}

#[test]
fn boot_loads_the_client_id_through_the_session_port() {
    let (_app, task) = app(FakeSession::default());

    assert_eq!(
        outputs(task),
        vec![shell::Message::Session(session::Message::ClientIdAbsent)]
    );
}

#[test]
fn a_stored_client_id_leads_to_restoring_the_session() {
    let session = FakeSession {
        client_id: Some("stored".to_owned()),
        ..FakeSession::default()
    };
    let (mut app, boot) = app(session);

    let loaded = outputs(boot);
    assert_eq!(
        loaded,
        vec![shell::Message::Session(session::Message::ClientIdLoaded(
            "stored".to_owned()
        ))]
    );
    let restored = outputs(app.update(loaded.into_iter().next().unwrap()));

    assert_eq!(
        restored,
        vec![shell::Message::Session(session::Message::NoSessionStored)]
    );
    assert_eq!(app.effects.session().restores.load(Ordering::SeqCst), 1);
}

#[test]
fn the_view_model_follows_each_update() {
    let (mut app, boot) = app(FakeSession::default());
    for message in outputs(boot) {
        let _ = app.update(message);
    }

    assert_eq!(app.view_model, shell::view_model(&app.shell));
    assert!(matches!(
        &app.view_model,
        shell::ViewModel::Session(model) if model.screen == Screen::FirstRun
    ));
}

#[test]
fn an_effect_without_outcome_produces_no_message() {
    let (mut app, mut running) = waiting_for_sign_in();

    running.run_until_stalled();

    assert_eq!(app.effects.session().saved.load(Ordering::SeqCst), 1);
    assert!(running.outputs().is_empty(), "SaveClientId has no outcome");
    assert!(!running.ended(), "sign-in is still waiting");
    let _ = app.update(shell::Message::Session(session::Message::CancelPressed));
}

#[test]
fn cancelling_sign_in_aborts_the_task_and_drops_its_future() {
    let (mut app, mut running) = waiting_for_sign_in();
    running.run_until_stalled();
    let dropped = Arc::clone(&app.effects.session().sign_in_dropped);
    assert!(!running.ended(), "sign-in is waiting");
    assert!(!dropped.load(Ordering::SeqCst));

    let cancel = app.update(shell::Message::Session(session::Message::CancelPressed));
    running.run_until_stalled();

    assert!(outputs(cancel).is_empty());
    assert!(running.ended(), "the sign-in task ended");
    assert!(
        dropped.load(Ordering::SeqCst),
        "the sign-in future was dropped"
    );
    assert!(running.outputs().is_empty());
}

/// An app on the first-run screen that has just asked to sign in, and the running task.
fn waiting_for_sign_in() -> (App<FakeSession, FakePlayback>, Running) {
    let (mut app, boot) = app(FakeSession::default());
    for message in outputs(boot) {
        let _ = app.update(message);
    }
    let _ = app.update(shell::Message::Session(session::Message::ClientIdChanged(
        "id".to_owned(),
    )));
    let sign_in = app.update(shell::Message::Session(session::Message::SignInPressed));
    (app, Running::spawn(sign_in))
}

/// A task running on a local executor, the way iced runs it: its stream is dropped once it ends.
struct Running {
    pool: LocalPool,
    outputs: Rc<RefCell<Vec<shell::Message>>>,
    ended: Rc<Cell<bool>>,
}

impl Running {
    fn spawn(task: Task<shell::Message>) -> Self {
        let pool = LocalPool::new();
        let outputs = Rc::new(RefCell::new(Vec::new()));
        let ended = Rc::new(Cell::new(false));
        let mut stream = iced_runtime::task::into_stream(task).expect("a task to run");
        let (into, done) = (Rc::clone(&outputs), Rc::clone(&ended));
        pool.spawner()
            .spawn_local(async move {
                while let Some(action) = stream.next().await {
                    if let Action::Output(message) = action {
                        into.borrow_mut().push(message);
                    }
                }
                drop(stream);
                done.set(true);
            })
            .expect("the pool accepts the task");
        Self {
            pool,
            outputs,
            ended,
        }
    }

    fn run_until_stalled(&mut self) {
        self.pool.run_until_stalled();
    }

    fn outputs(&self) -> Vec<shell::Message> {
        self.outputs.borrow().clone()
    }

    fn ended(&self) -> bool {
        self.ended.get()
    }
}

#[test]
fn a_tick_is_addressed_to_playback() {
    let at = Instant::now();

    assert_eq!(
        crate::tick(at),
        shell::Message::Playback(playback::Message::Tick(at))
    );
}

#[test]
fn signing_out_from_the_now_playing_screen_is_addressed_to_the_session() {
    assert_eq!(
        crate::from_playback(crate::playback::Action::SignOut),
        shell::Message::Session(session::Message::SignOutPressed)
    );
    assert_eq!(
        crate::from_playback(crate::playback::Action::Playback(
            playback::Message::NextPressed
        )),
        shell::Message::Playback(playback::Message::NextPressed)
    );
}

#[test]
fn the_trace_never_shows_a_client_id() {
    let secret = "c0ffee-client-id";
    let messages = [
        shell::Message::Session(session::Message::ClientIdLoaded(secret.to_owned())),
        shell::Message::Session(session::Message::ClientIdChanged(secret.to_owned())),
    ];
    let effects = [
        shell::Effect::Session(session::Effect::SaveClientId(secret.to_owned())),
        shell::Effect::Session(session::Effect::RestoreSession(secret.to_owned())),
        shell::Effect::Session(session::Effect::StartSignIn(secret.to_owned())),
    ];

    for message in &messages {
        let line = trace::message_line(message);
        assert!(!line.contains(secret), "{line}");
    }
    for effect in &effects {
        let line = trace::effect_line(effect);
        assert!(!line.contains(secret), "{line}");
    }
    assert_eq!(
        trace::effect_line(&effects[1]),
        "effect Session(RestoreSession(<client id>))"
    );
}
