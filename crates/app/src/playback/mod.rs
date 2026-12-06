//! Views for the `playback` domain.
//!
//! Renders `encore_core::playback::ViewModel`. Decides nothing: texts, the
//! play/pause action and which controls are enabled come from the view model.

use encore_core::playback::{Content, Message, PlayPauseAction, TrackView, ViewModel};
use iced::Element;
use iced::widget::{button, column, progress_bar, row, space, text};

/// What the now-playing screen asks for.
#[derive(Debug, Clone)]
pub enum Action {
    Playback(Message),
    SignOut,
}

/// The now-playing screen. `notice` is the session's keyring warning, if any.
pub fn view<'a>(vm: &'a ViewModel, notice: Option<&'a str>) -> Element<'a, Action> {
    let content: Element<'a, Action> = match &vm.content {
        Content::Loading => text("Loading…").into(),
        Content::NoActiveDevice { message } => text(message).into(),
        Content::NothingToShow { device, message } => {
            column![text(device), text(message)].spacing(4).into()
        }
        Content::Track(track) => track_view(track),
    };

    let play_pause_label = match vm.controls.play_pause {
        PlayPauseAction::Play => "Play",
        PlayPauseAction::Pause => "Pause",
    };
    let controls = row![
        button(text("Previous")).on_press_maybe(
            vm.controls
                .previous_enabled
                .then_some(Action::Playback(Message::PreviousPressed)),
        ),
        button(text(play_pause_label)).on_press_maybe(
            vm.controls
                .play_pause_enabled
                .then_some(Action::Playback(Message::PlayPausePressed)),
        ),
        button(text("Next")).on_press_maybe(
            vm.controls
                .next_enabled
                .then_some(Action::Playback(Message::NextPressed)),
        ),
    ]
    .spacing(8);

    column![
        content,
        optional_text(vm.stale_notice.as_deref()),
        controls,
        optional_text(vm.error.as_deref()),
        optional_text(notice),
        button(text("Sign out")).on_press(Action::SignOut),
    ]
    .spacing(12)
    .padding(20)
    .into()
}

/// Title, artists, album, device, and elapsed and total time with a progress bar.
fn track_view(track: &TrackView) -> Element<'_, Action> {
    column![
        text(&track.title).size(24),
        text(&track.artists),
        text(&track.album),
        text(&track.device),
        row![
            text(&track.elapsed_text),
            progress_bar(0.0..=1.0, track.progress),
            text(&track.duration_text),
        ]
        .spacing(8),
    ]
    .spacing(4)
    .into()
}

fn optional_text(value: Option<&str>) -> Element<'_, Action> {
    match value {
        Some(value) => text(value).into(),
        None => space().into(),
    }
}
