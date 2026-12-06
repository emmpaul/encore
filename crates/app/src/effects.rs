//! Carries out `shell`'s effects as `iced::Task`s through the real ports.

use std::sync::Arc;
use std::time::Instant;

use encore_core::{playback, session, shell};
use iced::Task;
use iced::task::Handle;

/// The ports, and the handle of the running sign-in.
pub(crate) struct Effects<S, P> {
    session: Arc<S>,
    playback: Arc<P>,
    /// Aborts the task running `StartSignIn`; aborting drops its future.
    sign_in: Option<Handle>,
}

impl<S, P> Effects<S, P>
where
    S: session::Port + Send + Sync + 'static,
    P: playback::Port + Send + Sync + 'static,
{
    pub(crate) fn new(session: S, playback: P) -> Self {
        Self {
            session: Arc::new(session),
            playback: Arc::new(playback),
            sign_in: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn session(&self) -> &S {
        &self.session
    }

    /// The task carrying out `effect`.
    pub(crate) fn run(&mut self, effect: shell::Effect) -> Task<shell::Message> {
        match effect {
            shell::Effect::AbortSignIn => {
                if let Some(handle) = self.sign_in.take() {
                    handle.abort();
                }
                Task::none()
            }
            shell::Effect::Session(session::Effect::StartSignIn(_)) => {
                let (task, handle) = self.perform(effect).abortable();
                self.sign_in = Some(handle);
                task
            }
            effect => self.perform(effect),
        }
    }

    /// Runs `effect` through `shell::run_effect`; an effect without outcome produces no message.
    fn perform(&self, effect: shell::Effect) -> Task<shell::Message> {
        let session = Arc::clone(&self.session);
        let playback = Arc::clone(&self.playback);
        Task::future(
            async move { shell::run_effect(effect, &*session, &*playback, Instant::now).await },
        )
        .and_then(Task::done)
    }
}
