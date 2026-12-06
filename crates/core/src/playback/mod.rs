//! Domain `playback`: what is playing on the Active Device and steering it.
//!
//! Interface: [`State`], [`Message`], [`Effect`], [`update`], [`view_model`].
//! Time enters only through the instants carried by messages.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::shared::Error;

#[cfg(test)]
mod tests;

/// How long after a response the next fetch is due, while the window is visible.
const FETCH_INTERVAL: Duration = Duration::from_secs(1);

/// How long a failed command's message stays shown.
const ERROR_SHOWN_FOR: Duration = Duration::from_secs(10);

/// What Spotify reports about playback on the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Playback {
    NoActiveDevice,
    /// A Device is active but plays nothing that can be shown as a track
    /// (an episode, an ad, or nothing loaded).
    NothingToShow {
        device: String,
    },
    Track {
        device: String,
        title: String,
        /// In the order Spotify gives them.
        artists: Vec<String>,
        album: String,
        duration: Duration,
        position: Duration,
        is_playing: bool,
        allowed: AllowedActions,
    },
}

/// Which actions Spotify currently allows on the Active Device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllowedActions {
    pub pause: bool,
    pub resume: bool,
    pub skip_next: bool,
    pub skip_previous: bool,
}

/// A playback command for the Active Device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Play,
    Pause,
    Next,
    Previous,
}

/// What can happen to playback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Time passes; `app` sends one every 250 ms.
    Tick(Instant),
    /// The window became visible (`true`) or hidden (`false`).
    WindowVisibilityChanged(bool),
    /// Playback was fetched; `at` is when the response arrived.
    PlaybackFetched {
        playback: Playback,
        at: Instant,
    },
    /// Fetching playback failed; `at` is when the failure arrived.
    FetchFailed {
        error: Error,
        at: Instant,
    },
    /// The user activated the play/pause control.
    PlayPausePressed,
    NextPressed,
    PreviousPressed,
    /// A command sent through `SendCommand` succeeded; `at` is when the answer arrived.
    CommandSucceeded {
        at: Instant,
    },
    /// A command sent through `SendCommand` failed; `at` is when the failure arrived.
    CommandFailed {
        error: Error,
        at: Instant,
    },
}

/// What playback needs done outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    FetchPlayback,
    SendCommand(Command),
    /// Spotify no longer honours the Session. Addressed to `shell`, not to the outside.
    SessionEnded,
}

/// Everything playback remembers.
#[derive(Debug, Clone)]
pub struct State {
    /// The latest instant seen in any message.
    now: Option<Instant>,
    report: Option<Report>,
    visible: bool,
    fetch_in_flight: bool,
    /// When the next fetch is due; `None` means due now.
    next_fetch_at: Option<Instant>,
    /// No fetch before this instant, whatever else happens (Spotify asked to slow down).
    not_before: Option<Instant>,
    /// The last fetch failed: what is shown may be out of date.
    stale: bool,
    /// What the last command is expected to have done, shown until a report replaces it.
    expectation: Option<Progress>,
    /// A command was sent and not answered yet.
    command_in_flight: bool,
    /// Commands pressed while another was in flight, sent one at a time in press order
    /// so that Spotify receives them in that order.
    queued: VecDeque<Command>,
    /// The fetch in flight was requested after every command had been answered,
    /// so its report replaces the expectation.
    fetch_replaces_expectation: bool,
    /// A command was answered while a fetch was in flight: fetch again as soon as it returns.
    fetch_again_on_return: bool,
    /// The last command failure and when it arrived.
    command_error: Option<(Error, Instant)>,
}

/// Where playback stands on the shown track: `position` at the instant `since`.
#[derive(Debug, Clone, Copy)]
struct Progress {
    position: Duration,
    is_playing: bool,
    since: Instant,
}

impl Default for State {
    fn default() -> Self {
        Self {
            now: None,
            report: None,
            visible: true,
            fetch_in_flight: false,
            next_fetch_at: None,
            not_before: None,
            stale: false,
            expectation: None,
            command_in_flight: false,
            queued: VecDeque::new(),
            fetch_replaces_expectation: false,
            fetch_again_on_return: false,
            command_error: None,
        }
    }
}

/// The last playback reported by Spotify and when it arrived.
#[derive(Debug, Clone)]
struct Report {
    playback: Playback,
    at: Instant,
}

impl State {
    fn see(&mut self, instant: Instant) {
        self.now = Some(self.now.map_or(instant, |now| now.max(instant)));
    }

    /// Returns `FetchPlayback` if a fetch is due now, and records it in flight.
    fn fetch_if_due(&mut self) -> Vec<Effect> {
        let reached = |at: Option<Instant>| match (at, self.now) {
            (None, _) => true,
            (Some(at), Some(now)) => now >= at,
            (Some(_), None) => false,
        };
        let due = reached(self.next_fetch_at) && reached(self.not_before);
        if due && self.visible && !self.fetch_in_flight {
            self.fetch_in_flight = true;
            self.fetch_replaces_expectation = !self.commands_outstanding();
            vec![Effect::FetchPlayback]
        } else {
            Vec::new()
        }
    }

    /// Bookkeeping when a fetch, successful or not, comes back at `at`.
    fn fetch_returned(&mut self, at: Instant) {
        self.see(at);
        self.fetch_in_flight = false;
        self.next_fetch_at = if self.fetch_again_on_return {
            None
        } else {
            Some(at + FETCH_INTERVAL)
        };
        self.fetch_again_on_return = false;
    }

    /// Whether a command is in flight or waiting to be sent.
    fn commands_outstanding(&self) -> bool {
        self.command_in_flight || !self.queued.is_empty()
    }

    /// Bookkeeping when a command is answered at `at`: sends the next queued command,
    /// or, once none is left, makes a fetch due.
    fn command_answered(&mut self, at: Instant) -> Vec<Effect> {
        self.see(at);
        self.command_in_flight = false;
        if let Some(next) = self.queued.pop_front() {
            self.command_in_flight = true;
            return vec![Effect::SendCommand(next)];
        }
        self.next_fetch_at = None;
        self.fetch_again_on_return = self.fetch_in_flight;
        self.fetch_if_due()
    }

    /// The progress shown on the current track: the expectation if any, else the report.
    fn progress(&self) -> Option<Progress> {
        match self.report.as_ref()? {
            Report {
                playback:
                    Playback::Track {
                        position,
                        is_playing,
                        ..
                    },
                at,
            } => Some(self.expectation.unwrap_or(Progress {
                position: *position,
                is_playing: *is_playing,
                since: *at,
            })),
            _ => None,
        }
    }

    /// The elapsed time shown on the current track at the latest instant seen.
    fn elapsed(&self) -> Option<Duration> {
        let progress = self.progress()?;
        let duration = match self.report.as_ref()?.playback {
            Playback::Track { duration, .. } => duration,
            _ => return None,
        };
        Some(interpolate(progress, duration, self.now))
    }

    /// Records what `command` is expected to do, shown at once, and returns it to send.
    fn send(&mut self, command: Command) -> Vec<Effect> {
        let (Some(progress), Some(elapsed), Some(now)) =
            (self.progress(), self.elapsed(), self.now)
        else {
            return Vec::new();
        };
        let (position, is_playing) = match command {
            Command::Pause => (elapsed, false),
            Command::Play => (elapsed, true),
            Command::Next | Command::Previous => (Duration::ZERO, progress.is_playing),
        };
        self.expectation = Some(Progress {
            position,
            is_playing,
            since: now,
        });
        // A fetch already in flight was requested before this command.
        self.fetch_replaces_expectation = false;
        if self.command_in_flight {
            self.queued.push_back(command);
            Vec::new()
        } else {
            self.command_in_flight = true;
            vec![Effect::SendCommand(command)]
        }
    }

    fn send_if(&mut self, enabled: bool, command: Command) -> Vec<Effect> {
        if enabled {
            self.send(command)
        } else {
            Vec::new()
        }
    }

    /// The controls, from the shown playback and what Spotify allows.
    fn controls(&self) -> Controls {
        match (self.report.as_ref().map(|r| &r.playback), self.progress()) {
            (Some(Playback::Track { allowed, .. }), Some(progress)) => {
                let (play_pause, play_pause_enabled) = if progress.is_playing {
                    (PlayPauseAction::Pause, allowed.pause)
                } else {
                    (PlayPauseAction::Play, allowed.resume)
                };
                Controls {
                    play_pause,
                    play_pause_enabled,
                    next_enabled: allowed.skip_next,
                    previous_enabled: allowed.skip_previous,
                }
            }
            _ => Controls {
                play_pause: PlayPauseAction::Play,
                play_pause_enabled: false,
                next_enabled: false,
                previous_enabled: false,
            },
        }
    }

    /// The state before anything is known: what a fresh Session starts from.
    /// The first `Tick` (or the window becoming visible) fetches playback.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Everything the now-playing view may show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewModel {
    pub content: Content,
    /// Shown while the last attempt to fetch playback failed.
    pub stale_notice: Option<String>,
    pub controls: Controls,
    /// A transient message about a failed command.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// No playback has been reported yet.
    Loading,
    NoActiveDevice {
        message: String,
    },
    NothingToShow {
        device: String,
        message: String,
    },
    Track(TrackView),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackView {
    pub title: String,
    /// All artist names, in Spotify's order, ready to display.
    pub artists: String,
    pub album: String,
    pub device: String,
    pub is_playing: bool,
    /// Never more than `duration`.
    pub elapsed: Duration,
    pub duration: Duration,
    pub elapsed_text: String,
    pub duration_text: String,
    /// The elapsed share of the duration, in `0.0..=1.0`; `0.0` when the duration is zero.
    pub progress: f32,
}

/// `progress` is never NaN (see [`progress`]), so equality is reflexive.
impl Eq for TrackView {}

/// The playback controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Controls {
    /// The action the play/pause control presents.
    pub play_pause: PlayPauseAction,
    pub play_pause_enabled: bool,
    pub next_enabled: bool,
    pub previous_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayPauseAction {
    Play,
    Pause,
}

pub fn update(state: &mut State, message: Message) -> Vec<Effect> {
    match message {
        Message::Tick(now) => {
            state.see(now);
            if state
                .command_error
                .as_ref()
                .is_some_and(|(_, at)| now >= *at + ERROR_SHOWN_FOR)
            {
                state.command_error = None;
            }
            state.fetch_if_due()
        }
        Message::WindowVisibilityChanged(visible) => {
            let shown = visible && !state.visible;
            state.visible = visible;
            if shown {
                state.next_fetch_at = None;
            }
            state.fetch_if_due()
        }
        Message::PlaybackFetched { playback, at } => {
            if state.fetch_replaces_expectation {
                state.expectation = None;
            }
            state.report = Some(Report { playback, at });
            state.stale = false;
            state.fetch_returned(at);
            state.fetch_if_due()
        }
        Message::FetchFailed {
            error: Error::SessionEnded,
            at,
        } => {
            state.fetch_returned(at);
            vec![Effect::SessionEnded]
        }
        Message::FetchFailed { error, at } => {
            state.stale = true;
            if let Error::RateLimited { retry_after } = error {
                state.not_before = Some(at + retry_after);
            }
            state.fetch_returned(at);
            state.fetch_if_due()
        }
        Message::CommandSucceeded { at } => {
            state.command_error = None;
            state.command_answered(at)
        }
        Message::CommandFailed {
            error: Error::SessionEnded,
            at,
        } => {
            state.queued.clear();
            state.see(at);
            state.command_in_flight = false;
            vec![Effect::SessionEnded]
        }
        Message::CommandFailed { error, at } => {
            // The queued commands were pressed against an expectation that did not hold.
            state.queued.clear();
            state.expectation = None;
            if let Error::RateLimited { retry_after } = error {
                state.not_before = Some(at + retry_after);
            }
            state.command_error = Some((error, at));
            state.command_answered(at)
        }
        Message::PlayPausePressed => {
            let controls = state.controls();
            let command = match controls.play_pause {
                PlayPauseAction::Pause => Command::Pause,
                PlayPauseAction::Play => Command::Play,
            };
            state.send_if(controls.play_pause_enabled, command)
        }
        Message::NextPressed => {
            let enabled = state.controls().next_enabled;
            state.send_if(enabled, Command::Next)
        }
        Message::PreviousPressed => {
            let enabled = state.controls().previous_enabled;
            state.send_if(enabled, Command::Previous)
        }
    }
}

pub fn view_model(state: &State) -> ViewModel {
    let content = match state.report.as_ref().map(|r| &r.playback) {
        None => Content::Loading,
        Some(Playback::NoActiveDevice) => Content::NoActiveDevice {
            message: "No active device".to_string(),
        },
        Some(Playback::NothingToShow { device }) => Content::NothingToShow {
            device: device.clone(),
            message: "Nothing to show".to_string(),
        },
        Some(Playback::Track {
            device,
            title,
            artists,
            album,
            duration,
            ..
        }) => {
            let elapsed = state.elapsed().unwrap_or_default();
            Content::Track(TrackView {
                title: title.clone(),
                artists: artists.join(", "),
                album: album.clone(),
                device: device.clone(),
                is_playing: state.progress().is_some_and(|p| p.is_playing),
                elapsed,
                duration: *duration,
                elapsed_text: format_time(elapsed),
                duration_text: format_time(*duration),
                progress: progress(elapsed, *duration),
            })
        }
    };
    ViewModel {
        content,
        stale_notice: state
            .stale
            .then(|| "This information may be out of date".to_string()),
        controls: state.controls(),
        error: state
            .command_error
            .as_ref()
            .map(|(error, _)| command_error_message(error).to_string()),
    }
}

/// The elapsed time at `now`, never past `duration`.
fn interpolate(progress: Progress, duration: Duration, now: Option<Instant>) -> Duration {
    let advanced = match now {
        Some(now) if progress.is_playing => now.saturating_duration_since(progress.since),
        _ => Duration::ZERO,
    };
    (progress.position + advanced).min(duration)
}

/// The elapsed share of `duration`, in `0.0..=1.0`. Never NaN: `0.0` when `duration` is zero.
fn progress(elapsed: Duration, duration: Duration) -> f32 {
    if duration.is_zero() {
        0.0
    } else {
        (elapsed.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
    }
}

/// `m:ss`, or `h:mm:ss` from one hour.
fn format_time(time: Duration) -> String {
    let total = time.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// What the user is told when a command fails with `error`.
fn command_error_message(error: &Error) -> &'static str {
    match error {
        Error::PremiumRequired => "Controlling playback requires Spotify Premium",
        Error::DeviceUnavailable => "The device is no longer available",
        Error::Unreachable => "Spotify could not be reached",
        Error::RateLimited { .. } => "Spotify asked Encore to slow down; try again in a moment",
        Error::AccessDenied
        | Error::ClientRejected
        | Error::AddressInUse
        | Error::SessionEnded
        | Error::Other => "Spotify could not carry out the command",
    }
}

/// What the outside must provide to carry out playback's effects.
///
/// Implemented by the real adapter in `encore-spotify` and by a fake in `core`'s tests.
/// Futures are `Send` so that `app` can run them on its executor.
pub trait Port {
    /// What Spotify reports about playback on the account.
    fn fetch_playback(&self) -> impl Future<Output = Result<Playback, Error>> + Send;

    /// Sends `command` to the Active Device.
    fn send_command(&self, command: Command) -> impl Future<Output = Result<(), Error>> + Send;
}
