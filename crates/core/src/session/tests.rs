//! Tests of the `session` domain, through its interface only.

use super::{Effect, Message, Screen, State, update, view_model};

const REDIRECT_URI: &str = "http://127.0.0.1:8898/callback";

/// A state that has just learnt that no Client ID is stored.
fn first_run() -> State {
    let mut state = State::default();
    update(&mut state, Message::Started);
    update(&mut state, Message::ClientIdAbsent);
    state
}

/// A state relaunched with a stored Client ID and no stored Session.
fn signed_out_with(client_id: &str) -> State {
    let mut state = State::default();
    update(&mut state, Message::Started);
    update(&mut state, Message::ClientIdLoaded(client_id.into()));
    update(&mut state, Message::NoSessionStored);
    state
}

/// A state waiting for the browser after sign-in was started with `client_id`.
fn waiting_with(client_id: &str) -> State {
    let mut state = signed_out_with(client_id);
    update(&mut state, Message::SignInPressed);
    state
}

mod client_id_is_remembered {
    use super::*;

    #[test]
    fn relaunch_after_a_client_id_was_stored() {
        let state = signed_out_with("abc123");

        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
        assert!(view.sign_in_enabled);
    }
}

/// A disabled control does nothing: pressing it returns no effect and changes nothing.
mod disabled_controls_do_nothing {
    use super::*;

    #[test]
    fn sign_in_pressed_while_waiting_for_the_browser() {
        let mut state = waiting_with("abc123");
        let before = view_model(&state);

        let effects = update(&mut state, Message::SignInPressed);

        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!(view_model(&state), before);
    }

    #[test]
    fn sign_in_pressed_while_signed_in() {
        let mut state = signed_in_with("abc123");
        let before = view_model(&state);

        let effects = update(&mut state, Message::SignInPressed);

        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!(view_model(&state), before);
    }

    #[test]
    fn sign_in_pressed_while_starting() {
        let mut state = State::default();
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));
        let before = view_model(&state);

        let effects = update(&mut state, Message::SignInPressed);

        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!(view_model(&state), before);
    }

    #[test]
    fn cancel_pressed_while_signed_in() {
        let mut state = signed_in_with("abc123");
        let before = view_model(&state);

        let effects = update(&mut state, Message::CancelPressed);

        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!(view_model(&state), before);
    }

    #[test]
    fn cancel_pressed_on_the_sign_in_screen() {
        let mut state = signed_out_with("abc123");
        let before = view_model(&state);

        let effects = update(&mut state, Message::CancelPressed);

        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!(view_model(&state), before);
    }
}

/// A sign-in result counts only while waiting for the browser; otherwise it is ignored.
mod sign_in_results_out_of_turn_are_ignored {
    use super::*;
    use crate::shared::Error;

    fn results() -> [Message; 2] {
        [
            Message::SignInSucceeded {
                keyring_unavailable: true,
            },
            Message::SignInFailed(Error::AccessDenied),
        ]
    }

    fn assert_ignored_in(make: impl Fn() -> State) {
        for result in results() {
            let mut state = make();
            let before = view_model(&state);

            let effects = update(&mut state, result.clone());

            assert!(effects.is_empty(), "{result:?}: {effects:?}");
            assert_eq!(view_model(&state), before, "{result:?}");
        }
    }

    #[test]
    fn after_the_user_cancelled() {
        assert_ignored_in(|| {
            let mut state = waiting_with("abc123");
            update(&mut state, Message::CancelPressed);
            state
        });
    }

    #[test]
    fn while_signed_in() {
        assert_ignored_in(|| signed_in_with("abc123"));
    }

    #[test]
    fn while_starting() {
        assert_ignored_in(|| {
            let mut state = State::default();
            update(&mut state, Message::Started);
            update(&mut state, Message::ClientIdLoaded("abc123".into()));
            state
        });
    }

    #[test]
    fn on_the_first_run_screen() {
        assert_ignored_in(first_run);
    }
}

mod sign_in_through_the_system_browser {
    use super::*;

    #[test]
    fn successful_sign_in() {
        let mut state = signed_out_with("abc123");

        let effects = update(&mut state, Message::SignInPressed);
        assert_eq!(
            effects,
            vec![
                Effect::SaveClientId("abc123".into()),
                Effect::StartSignIn("abc123".into()),
            ]
        );

        let effects = update(
            &mut state,
            Message::SignInSucceeded {
                keyring_unavailable: false,
            },
        );

        assert!(effects.is_empty());
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignedIn);
        assert_eq!(view.message, None);
    }

    #[test]
    fn successful_sign_in_from_the_first_run_screen() {
        let mut state = first_run();
        update(&mut state, Message::ClientIdChanged("abc123".into()));
        update(&mut state, Message::SignInPressed);

        update(
            &mut state,
            Message::SignInSucceeded {
                keyring_unavailable: false,
            },
        );

        assert_eq!(view_model(&state).screen, Screen::SignedIn);
    }

    #[test]
    fn waiting_for_the_browser() {
        let state = waiting_with("abc123");

        let view = view_model(&state);
        assert_eq!(view.screen, Screen::WaitingForBrowser);
        assert!(view.cancel_enabled);
        assert!(!view.sign_in_enabled);
    }

    #[test]
    fn user_cancels_while_waiting() {
        let mut state = waiting_with("abc123");

        let effects = update(&mut state, Message::CancelPressed);

        assert_eq!(effects, vec![Effect::CancelSignIn]);
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
        assert!(view.sign_in_enabled);
        assert!(!view.cancel_enabled);
    }
}

mod sign_in_failures_are_reported {
    use super::*;
    use crate::shared::Error;

    /// Fails a sign-in that is waiting for the browser and returns the message shown.
    fn fail_with(error: Error) -> String {
        let mut state = waiting_with("abc123");

        let effects = update(&mut state, Message::SignInFailed(error));

        assert!(effects.is_empty());
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
        assert!(view.sign_in_enabled);
        view.message.expect("a message naming the cause")
    }

    #[test]
    fn access_denied_in_the_browser() {
        let message = fail_with(Error::AccessDenied);

        assert!(message.contains("denied"), "{message}");
    }

    #[test]
    fn client_id_rejected() {
        let message = fail_with(Error::ClientRejected);

        assert!(message.contains("Client ID"), "{message}");
        assert!(message.contains(REDIRECT_URI), "{message}");
    }

    #[test]
    fn redirect_address_unavailable() {
        let message = fail_with(Error::AddressInUse);

        assert!(message.contains("127.0.0.1:8898"), "{message}");
        assert!(message.contains("in use"), "{message}");
    }

    #[test]
    fn network_unreachable() {
        let message = fail_with(Error::Unreachable);

        assert!(message.contains("could not be reached"), "{message}");
    }

    #[test]
    fn any_other_failure_is_still_reported() {
        let message = fail_with(Error::Other);

        assert!(message.contains("Sign-in failed"), "{message}");
    }

    #[test]
    fn a_new_sign_in_clears_the_previous_failure() {
        let mut state = waiting_with("abc123");
        update(&mut state, Message::SignInFailed(Error::AccessDenied));

        update(&mut state, Message::SignInPressed);

        assert_eq!(view_model(&state).message, None);
    }
}

/// A state signed in through the browser with `client_id`.
fn signed_in_with(client_id: &str) -> State {
    let mut state = waiting_with(client_id);
    update(
        &mut state,
        Message::SignInSucceeded {
            keyring_unavailable: false,
        },
    );
    state
}

mod session_survives_restarts {
    use super::*;
    use crate::shared::Error;

    #[test]
    fn the_starting_screen_offers_nothing_actionable() {
        let mut state = State::default();
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));

        let view = view_model(&state);
        assert_eq!(view.screen, Screen::Starting);
        assert!(!view.sign_in_enabled);
        assert!(!view.cancel_enabled);
        assert_eq!(view.client_id, "", "no Client ID field while starting");
    }

    #[test]
    fn an_unreachable_spotify_at_launch_keeps_the_stored_credentials() {
        let mut state = State::default();
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));

        let effects = update(
            &mut state,
            Message::SessionRestoreFailed(Error::Unreachable),
        );

        assert!(
            !effects.contains(&Effect::SignOut),
            "only a refusal of the credentials discards them"
        );
        assert!(effects.is_empty());
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
    }

    #[test]
    fn startup_loads_the_client_id_and_shows_no_sign_in_step_yet() {
        let mut state = State::default();

        let effects = update(&mut state, Message::Started);

        assert_eq!(effects, vec![Effect::LoadClientId]);
        assert_eq!(view_model(&state).screen, Screen::Starting);
    }

    #[test]
    fn a_stored_client_id_leads_to_restoring_the_session() {
        let mut state = State::default();
        update(&mut state, Message::Started);

        let effects = update(&mut state, Message::ClientIdLoaded("abc123".into()));

        assert_eq!(effects, vec![Effect::RestoreSession("abc123".into())]);
        assert_eq!(view_model(&state).screen, Screen::Starting);
    }

    #[test]
    fn no_session_is_restored_without_a_client_id() {
        let mut state = State::default();
        update(&mut state, Message::Started);

        let effects = update(&mut state, Message::ClientIdAbsent);

        assert!(effects.is_empty());
    }

    #[test]
    fn relaunch_while_signed_in() {
        let mut state = State::default();
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));

        let effects = update(&mut state, Message::SessionRestored);

        assert!(effects.is_empty());
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignedIn);
        assert_eq!(view.message, None);
    }

    #[test]
    fn a_restored_session_clears_an_earlier_failure_message() {
        let mut state = State::default();
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));
        update(
            &mut state,
            Message::SessionRestoreFailed(Error::Unreachable),
        );
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));

        update(&mut state, Message::SessionRestored);

        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignedIn);
        assert_eq!(view.message, None, "no failure message once signed in");
    }

    #[test]
    fn stored_credentials_no_longer_accepted_at_launch() {
        let mut state = State::default();
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));

        let effects = update(
            &mut state,
            Message::SessionRestoreFailed(Error::SessionEnded),
        );

        assert_eq!(effects, vec![Effect::DiscardCredentials]);
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
        assert!(view.sign_in_enabled);
        let message = view.message.expect("the session-ended message");
        assert!(message.contains("session has ended"), "{message}");
    }

    #[test]
    fn stored_credentials_no_longer_accepted_during_use() {
        let mut state = signed_in_with("abc123");

        let effects = update(&mut state, Message::SessionEnded);

        assert_eq!(effects, vec![Effect::DiscardCredentials]);
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
        assert!(view.sign_in_enabled);
        let message = view.message.expect("the session-ended message");
        assert!(message.contains("session has ended"), "{message}");
    }

    #[test]
    fn spotify_unreachable_at_launch_leaves_the_user_on_the_sign_in_screen() {
        let mut state = State::default();
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));

        update(
            &mut state,
            Message::SessionRestoreFailed(Error::Unreachable),
        );

        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
        let message = view.message.expect("a message naming the cause");
        assert!(message.contains("could not be reached"), "{message}");
    }
}

mod credentials_are_stored_in_the_system_keyring {
    use super::*;

    #[test]
    fn keyring_unavailable() {
        let mut state = waiting_with("abc123");

        let effects = update(
            &mut state,
            Message::SignInSucceeded {
                keyring_unavailable: true,
            },
        );

        assert!(effects.is_empty());
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignedIn);
        let message = view.message.expect("the keyring warning");
        assert!(
            message.contains("sign in again at the next launch"),
            "{message}"
        );
    }
}

mod sign_out {
    use super::*;

    #[test]
    fn sign_out() {
        let mut state = signed_in_with("abc123");

        let effects = update(&mut state, Message::SignOutPressed);
        assert_eq!(effects, vec![Effect::SignOut]);

        let effects = update(&mut state, Message::SignedOut);

        assert!(effects.is_empty());
        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
        assert!(view.sign_in_enabled);
        assert_eq!(view.message, None);
    }

    #[test]
    fn sign_out_does_not_forget_the_client_id() {
        let mut state = signed_in_with("abc123");

        let effects = update(&mut state, Message::SignOutPressed);

        assert!(
            !effects
                .iter()
                .any(|effect| matches!(effect, Effect::SaveClientId(_)))
        );
    }

    #[test]
    fn sign_out_clears_the_keyring_warning() {
        let mut state = waiting_with("abc123");
        update(
            &mut state,
            Message::SignInSucceeded {
                keyring_unavailable: true,
            },
        );

        update(&mut state, Message::SignOutPressed);
        update(&mut state, Message::SignedOut);

        assert_eq!(view_model(&state).message, None);
    }

    #[test]
    fn relaunch_after_sign_out() {
        let mut state = State::default();
        update(&mut state, Message::Started);
        update(&mut state, Message::ClientIdLoaded("abc123".into()));

        update(&mut state, Message::NoSessionStored);

        let view = view_model(&state);
        assert_eq!(view.screen, Screen::SignIn);
        assert_eq!(view.client_id, "abc123");
    }
}

mod client_id_is_supplied_by_the_user {
    use super::*;

    #[test]
    fn first_launch() {
        let state = first_run();

        let view = view_model(&state);
        assert_eq!(view.screen, Screen::FirstRun);
        assert_eq!(view.client_id, "");
        assert_eq!(view.redirect_uri, REDIRECT_URI);
        assert!(!view.sign_in_enabled);
    }

    #[test]
    fn client_id_entered() {
        let mut state = first_run();

        update(&mut state, Message::ClientIdChanged("abc123".into()));

        let view = view_model(&state);
        assert_eq!(view.screen, Screen::FirstRun);
        assert_eq!(view.client_id, "abc123");
        assert!(view.sign_in_enabled);
    }

    #[test]
    fn surrounding_whitespace_is_ignored() {
        let mut state = first_run();
        update(&mut state, Message::ClientIdChanged("  abc123 \n".into()));
        assert!(view_model(&state).sign_in_enabled);

        let effects = update(&mut state, Message::SignInPressed);

        assert!(effects.contains(&Effect::SaveClientId("abc123".into())));
        assert!(effects.contains(&Effect::StartSignIn("abc123".into())));
        assert_eq!(view_model(&state).client_id, "abc123");
    }

    #[test]
    fn blank_client_id() {
        let mut state = first_run();

        update(&mut state, Message::ClientIdChanged(" \t ".into()));

        assert!(!view_model(&state).sign_in_enabled);
    }

    #[test]
    fn sign_in_pressed_with_a_blank_client_id_does_nothing() {
        let mut state = first_run();
        update(&mut state, Message::ClientIdChanged("   ".into()));

        let effects = update(&mut state, Message::SignInPressed);

        assert!(effects.is_empty());
        assert_eq!(view_model(&state).screen, Screen::FirstRun);
    }
}
