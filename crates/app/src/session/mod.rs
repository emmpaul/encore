//! Views for the `session` domain.
//!
//! Renders `encore_core::session::ViewModel` and turns user input into session
//! messages. Decides nothing: which controls are enabled and every message
//! shown come from the view model.

use encore_core::session::{Message, Screen, ViewModel};
use iced::Element;
use iced::widget::{button, column, row, space, text, text_input};

/// The session screens: starting, first run, sign-in and waiting for the browser.
pub fn view(vm: &ViewModel) -> Element<'_, Message> {
    let body: Element<'_, Message> = match vm.screen {
        Screen::Starting => text("Starting…").into(),
        Screen::FirstRun => column![
            text("Welcome to Encore"),
            text(
                "Encore needs the Client ID of your own Spotify app. Create one in the \
                 Spotify Developer Dashboard and register the redirect URI below."
            ),
            client_id_form(vm),
        ]
        .spacing(12)
        .into(),
        Screen::SignIn => column![text("Sign in to Spotify"), client_id_form(vm)]
            .spacing(12)
            .into(),
        Screen::WaitingForBrowser => column![
            text("Waiting for you to sign in in your browser…"),
            button(text("Cancel"))
                .on_press_maybe(vm.cancel_enabled.then_some(Message::CancelPressed)),
        ]
        .spacing(12)
        .into(),
        // Once signed in, the now-playing view is shown instead.
        Screen::SignedIn => space().into(),
    };

    column![body, message(vm)].spacing(12).padding(20).into()
}

/// The Client ID field, the redirect URI to copy, and the sign-in button.
fn client_id_form(vm: &ViewModel) -> Element<'_, Message> {
    let sign_in = vm.sign_in_enabled.then_some(Message::SignInPressed);
    column![
        text("Client ID"),
        text_input("Client ID", &vm.client_id)
            .on_input(Message::ClientIdChanged)
            .on_submit_maybe(sign_in.clone()),
        text("Redirect URI"),
        // No `on_input`: read-only, but its text can still be selected and copied.
        text_input("", vm.redirect_uri),
        row![button(text("Sign in")).on_press_maybe(sign_in)],
    ]
    .spacing(8)
    .into()
}

/// The message for the user, if any.
fn message(vm: &ViewModel) -> Element<'_, Message> {
    match &vm.message {
        Some(message) => text(message).into(),
        None => space().into(),
    }
}
