//! Encore's binary: iced views and wiring. Views render view models and decide nothing.

mod effects;
mod playback;
mod session;
mod trace;

use std::time::{Duration, Instant};

use encore_core::{playback as playback_domain, session as session_domain, shell};
use encore_spotify::{PlaybackAdapter, SessionAdapter};
use iced::{Element, Subscription, Task};

use crate::effects::Effects;
use crate::trace::Trace;

fn main() -> iced::Result {
    iced::application(boot, App::update, App::view)
        .title("Encore")
        .subscription(App::subscription)
        .run()
}

/// Builds the application with the real adapters; iced calls it once.
fn boot() -> (App<SessionAdapter, PlaybackAdapter>, Task<shell::Message>) {
    let (session, playback) = encore_spotify::adapters();
    App::new(session, playback)
}

/// The application: `core`'s state, what the view shows, and the ports.
struct App<S, P> {
    shell: shell::State,
    /// `shell::view_model(&shell)`, refreshed after each update, so views can borrow it.
    view_model: shell::ViewModel,
    effects: Effects<S, P>,
    trace: Trace,
}

impl<S, P> App<S, P>
where
    S: session_domain::Port + Send + Sync + 'static,
    P: playback_domain::Port + Send + Sync + 'static,
{
    /// The application at launch, and the task telling `core` it has started.
    fn new(session: S, playback: P) -> (Self, Task<shell::Message>) {
        let shell = shell::State::default();
        let view_model = shell::view_model(&shell);
        let mut app = Self {
            shell,
            view_model,
            effects: Effects::new(session, playback),
            trace: Trace::from_env(),
        };
        let started = app.update(shell::Message::Session(session_domain::Message::Started));
        (app, started)
    }

    /// Hands `message` to `core` and runs the effects it returns.
    fn update(&mut self, message: shell::Message) -> Task<shell::Message> {
        self.trace.message(&message);
        let effects = shell::update(&mut self.shell, message);
        self.view_model = shell::view_model(&self.shell);
        Task::batch(effects.into_iter().map(|effect| {
            self.trace.effect(&effect);
            self.effects.run(effect)
        }))
    }

    fn view(&self) -> Element<'_, shell::Message> {
        match &self.view_model {
            shell::ViewModel::Session(model) => session::view(model).map(shell::Message::Session),
            shell::ViewModel::NowPlaying { playback, notice } => {
                playback::view(playback, notice.as_deref()).map(from_playback)
            }
        }
    }

    /// Time passing. No visibility subscription: iced 0.14 reports no visibility or
    /// minimised change on Wayland (nor occlusion anywhere), and focus is not
    /// visibility, so `core` keeps its default of visible.
    fn subscription(&self) -> Subscription<shell::Message> {
        iced::time::every(TICK).map(tick)
    }
}

/// How often `core` hears that time passes.
const TICK: Duration = Duration::from_millis(250);

/// The message the time subscription sends.
fn tick(at: Instant) -> shell::Message {
    shell::Message::Playback(playback_domain::Message::Tick(at))
}

/// What the now-playing screen asks for, addressed to the domain it belongs to.
fn from_playback(action: playback::Action) -> shell::Message {
    match action {
        playback::Action::Playback(message) => shell::Message::Playback(message),
        playback::Action::SignOut => {
            shell::Message::Session(session_domain::Message::SignOutPressed)
        }
    }
}

#[cfg(test)]
mod tests;
