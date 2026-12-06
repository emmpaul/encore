//! Tests of the `playback` domain, through its interface only: messages in,
//! effects and view model out. Modules are named after the requirements of the
//! `now-playing` and `playback-control` specs, tests after their scenarios.

use std::time::{Duration, Instant};

use super::*;

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn all_allowed() -> AllowedActions {
    AllowedActions {
        pause: true,
        resume: true,
        skip_next: true,
        skip_previous: true,
    }
}

fn track(is_playing: bool, position: Duration, duration: Duration) -> Playback {
    Playback::Track {
        device: "Kitchen speaker".to_string(),
        title: "Paranoid Android".to_string(),
        artists: vec!["Radiohead".to_string()],
        album: "OK Computer".to_string(),
        duration,
        position,
        is_playing,
        allowed: all_allowed(),
    }
}

fn playing() -> Playback {
    track(true, secs(30), secs(380))
}

fn paused() -> Playback {
    track(false, secs(30), secs(380))
}

fn fetched(state: &mut State, playback: Playback, at: Instant) -> Vec<Effect> {
    update(state, Message::PlaybackFetched { playback, at })
}

fn track_view(view: &ViewModel) -> &TrackView {
    match &view.content {
        Content::Track(track) => track,
        other => panic!("expected a track, got {other:?}"),
    }
}

mod current_track_is_shown {
    use super::*;

    #[test]
    fn track_playing() {
        let mut state = State::new();
        fetched(&mut state, playing(), Instant::now());

        let view = view_model(&state);
        let track = track_view(&view);
        assert_eq!(track.title, "Paranoid Android");
        assert_eq!(track.artists, "Radiohead");
        assert_eq!(track.album, "OK Computer");
        assert_eq!(track.device, "Kitchen speaker");
        assert!(track.is_playing);
    }

    #[test]
    fn track_paused() {
        let mut state = State::new();
        fetched(&mut state, paused(), Instant::now());

        let view = view_model(&state);
        let track = track_view(&view);
        assert_eq!(track.title, "Paranoid Android");
        assert_eq!(track.artists, "Radiohead");
        assert_eq!(track.album, "OK Computer");
        assert_eq!(track.device, "Kitchen speaker");
        assert!(!track.is_playing);
    }

    #[test]
    fn several_artists() {
        let mut state = State::new();
        let playback = Playback::Track {
            device: "Phone".to_string(),
            title: "Under Pressure".to_string(),
            artists: vec!["Queen".to_string(), "David Bowie".to_string()],
            album: "Hot Space".to_string(),
            duration: secs(248),
            position: secs(0),
            is_playing: true,
            allowed: all_allowed(),
        };
        fetched(&mut state, playback, Instant::now());

        assert_eq!(
            track_view(&view_model(&state)).artists,
            "Queen, David Bowie"
        );
    }
}

mod no_active_device_is_an_explicit_state {
    use super::*;

    #[test]
    fn nothing_is_active() {
        let mut state = State::new();
        fetched(&mut state, Playback::NoActiveDevice, Instant::now());

        let view = view_model(&state);
        assert_eq!(
            view.content,
            Content::NoActiveDevice {
                message: "No active device".to_string()
            }
        );
        assert_eq!(view.error, None, "not presented as an error");
    }

    #[test]
    fn a_device_becomes_active() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, Playback::NoActiveDevice, t0);
        fetched(&mut state, playing(), t0 + secs(1));

        assert_eq!(track_view(&view_model(&state)).device, "Kitchen speaker");
    }

    #[test]
    fn nothing_is_active_issues_no_command() {
        let mut state = State::new();
        let effects = fetched(&mut state, Playback::NoActiveDevice, Instant::now());

        assert!(
            effects.iter().all(|e| !matches!(e, Effect::SendCommand(_))),
            "never tries to activate a device: {effects:?}"
        );
    }
}

mod content_that_is_not_a_track {
    use super::*;

    fn nothing_to_show_on(device: &str) -> Content {
        Content::NothingToShow {
            device: device.to_string(),
            message: "Nothing to show".to_string(),
        }
    }

    // The adapter collapses episodes, ads and empty players into `NothingToShow`.
    #[test]
    fn podcast_episode_playing() {
        let mut state = State::new();
        let playback = Playback::NothingToShow {
            device: "Living room".to_string(),
        };
        fetched(&mut state, playback, Instant::now());

        assert_eq!(
            view_model(&state).content,
            nothing_to_show_on("Living room")
        );
    }

    #[test]
    fn active_device_with_nothing_loaded() {
        let mut state = State::new();
        let playback = Playback::NothingToShow {
            device: "Desk".to_string(),
        };
        fetched(&mut state, playback, Instant::now());

        assert_eq!(view_model(&state).content, nothing_to_show_on("Desk"));
    }
}

mod before_the_first_report {
    use super::*;

    #[test]
    fn shows_that_playback_is_loading() {
        let state = State::new();

        assert_eq!(view_model(&state).content, Content::Loading);
    }
}

fn tick(state: &mut State, now: Instant) -> Vec<Effect> {
    update(state, Message::Tick(now))
}

fn elapsed(state: &State) -> Duration {
    track_view(&view_model(state)).elapsed
}

mod playback_progress_is_shown {
    use super::*;

    #[test]
    fn progress_advances_while_playing() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, track(true, secs(30), secs(380)), t0);

        tick(&mut state, t0 + secs(1));

        assert_eq!(elapsed(&state), secs(31));
    }

    #[test]
    fn progress_advances_between_ticks_by_the_time_passed() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, track(true, secs(30), secs(380)), t0);

        tick(&mut state, t0 + Duration::from_millis(250));
        assert_eq!(elapsed(&state), Duration::from_millis(30_250));
        tick(&mut state, t0 + Duration::from_millis(500));
        assert_eq!(elapsed(&state), Duration::from_millis(30_500));
    }

    #[test]
    fn progress_holds_while_paused() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, track(false, secs(30), secs(380)), t0);

        tick(&mut state, t0 + secs(5));

        assert_eq!(elapsed(&state), secs(30));
    }

    #[test]
    fn progress_is_corrected() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, track(true, secs(30), secs(380)), t0);
        tick(&mut state, t0 + secs(2));
        assert_eq!(elapsed(&state), secs(32));

        fetched(&mut state, track(true, secs(100), secs(380)), t0 + secs(2));
        assert_eq!(elapsed(&state), secs(100));

        tick(&mut state, t0 + secs(3));
        assert_eq!(elapsed(&state), secs(101));
    }

    #[test]
    fn end_of_track() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, track(true, secs(378), secs(380)), t0);

        tick(&mut state, t0 + secs(10));

        assert_eq!(elapsed(&state), secs(380));
    }

    #[test]
    fn total_duration_is_shown() {
        let mut state = State::new();
        fetched(&mut state, track(true, secs(30), secs(380)), Instant::now());

        assert_eq!(track_view(&view_model(&state)).duration, secs(380));
    }

    #[test]
    fn times_are_shown_as_minutes_and_seconds() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, track(true, secs(65), secs(380)), t0);
        tick(&mut state, t0 + Duration::from_millis(1_900));

        let view = view_model(&state);
        let track = track_view(&view);
        assert_eq!(track.elapsed_text, "1:06");
        assert_eq!(track.duration_text, "6:20");
    }

    #[test]
    fn times_of_an_hour_or_more_show_hours() {
        let mut state = State::new();
        fetched(
            &mut state,
            track(false, secs(5), secs(3_725)),
            Instant::now(),
        );

        let view = view_model(&state);
        let track = track_view(&view);
        assert_eq!(track.elapsed_text, "0:05");
        assert_eq!(track.duration_text, "1:02:05");
    }

    fn progress(state: &State) -> f32 {
        track_view(&view_model(state)).progress
    }

    #[test]
    fn progress_is_the_elapsed_share_of_the_duration() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, track(true, secs(30), secs(120)), t0);
        assert_eq!(progress(&state), 0.25);

        tick(&mut state, t0 + secs(30));

        assert_eq!(progress(&state), 0.5);
    }

    #[test]
    fn progress_is_zero_for_a_track_without_duration() {
        let mut state = State::new();
        fetched(&mut state, track(true, secs(0), secs(0)), Instant::now());

        assert_eq!(progress(&state), 0.0);
    }

    #[test]
    fn progress_is_full_at_the_end_of_the_track() {
        let t0 = Instant::now();
        let mut state = State::new();
        fetched(&mut state, track(true, secs(378), secs(380)), t0);

        tick(&mut state, t0 + secs(10));

        assert_eq!(progress(&state), 1.0);
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn visibility(state: &mut State, visible: bool) -> Vec<Effect> {
    update(state, Message::WindowVisibilityChanged(visible))
}

const FETCH: Effect = Effect::FetchPlayback;

/// A state that has fetched `playback`, whose response arrived at `at`.
fn after_fetch(playback: Playback, at: Instant) -> State {
    let mut state = State::new();
    assert_eq!(tick(&mut state, at), vec![FETCH]);
    fetched(&mut state, playback, at);
    state
}

mod playback_state_stays_fresh {
    use super::*;

    #[test]
    fn first_tick_fetches() {
        let mut state = State::new();

        assert_eq!(tick(&mut state, Instant::now()), vec![FETCH]);
    }

    #[test]
    fn fetch_is_due_one_second_after_the_previous_response() {
        let t0 = Instant::now();
        let mut state = State::new();
        tick(&mut state, t0);
        fetched(&mut state, playing(), t0 + ms(300));

        assert_eq!(tick(&mut state, t0 + ms(1_250)), vec![]);
        assert_eq!(tick(&mut state, t0 + ms(1_300)), vec![FETCH]);
    }

    #[test]
    fn no_fetch_while_one_is_in_flight() {
        let t0 = Instant::now();
        let mut state = State::new();
        tick(&mut state, t0);

        assert_eq!(tick(&mut state, t0 + secs(1)), vec![]);
        assert_eq!(tick(&mut state, t0 + secs(5)), vec![]);
    }

    #[test]
    fn no_fetch_while_hidden() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        visibility(&mut state, false);

        assert_eq!(tick(&mut state, t0 + secs(1)), vec![]);
        assert_eq!(tick(&mut state, t0 + secs(60)), vec![]);
    }

    #[test]
    fn window_shown_again() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        visibility(&mut state, false);
        tick(&mut state, t0 + secs(30));

        assert_eq!(visibility(&mut state, true), vec![FETCH]);

        fetched(&mut state, paused(), t0 + ms(30_200));
        assert!(!track_view(&view_model(&state)).is_playing);
    }

    #[test]
    fn window_shown_again_soon_after_a_response_fetches_at_once() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        visibility(&mut state, false);
        tick(&mut state, t0 + ms(250));

        assert_eq!(visibility(&mut state, true), vec![FETCH]);
    }

    #[test]
    fn window_shown_while_a_fetch_is_in_flight_does_not_fetch_twice() {
        let t0 = Instant::now();
        let mut state = State::new();
        tick(&mut state, t0);
        visibility(&mut state, false);

        assert_eq!(visibility(&mut state, true), vec![]);
    }

    #[test]
    fn window_already_visible_does_not_fetch_early() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(250));

        assert_eq!(visibility(&mut state, true), vec![]);
    }

    #[test]
    fn track_changed_on_another_device() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);

        assert_eq!(tick(&mut state, t0 + secs(1)), vec![FETCH]);
        let other = Playback::Track {
            device: "Kitchen speaker".to_string(),
            title: "Karma Police".to_string(),
            artists: vec!["Radiohead".to_string()],
            album: "OK Computer".to_string(),
            duration: secs(264),
            position: secs(0),
            is_playing: true,
            allowed: all_allowed(),
        };
        fetched(&mut state, other, t0 + ms(1_400));

        assert_eq!(track_view(&view_model(&state)).title, "Karma Police");
    }

    #[test]
    fn polling_continues_while_no_device_is_active() {
        let t0 = Instant::now();
        let mut state = after_fetch(Playback::NoActiveDevice, t0);

        assert_eq!(tick(&mut state, t0 + secs(1)), vec![FETCH]);
        fetched(&mut state, playing(), t0 + ms(1_300));
        assert_eq!(track_view(&view_model(&state)).device, "Kitchen speaker");
    }
}

fn fetch_failed(state: &mut State, error: crate::shared::Error, at: Instant) -> Vec<Effect> {
    update(state, Message::FetchFailed { error, at })
}

const STALE: Option<&str> = Some("This information may be out of date");

fn stale_notice(state: &State) -> Option<String> {
    view_model(state).stale_notice
}

mod stale_information_is_marked {
    use super::*;
    use crate::shared::Error;

    #[test]
    fn connection_lost() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        assert_eq!(stale_notice(&state), None);
        tick(&mut state, t0 + secs(1));

        fetch_failed(&mut state, Error::Unreachable, t0 + ms(1_200));

        assert_eq!(track_view(&view_model(&state)).title, "Paranoid Android");
        assert_eq!(stale_notice(&state).as_deref(), STALE);
    }

    #[test]
    fn keeps_trying_after_a_failure() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + secs(1));
        fetch_failed(&mut state, Error::Unreachable, t0 + ms(1_200));

        assert_eq!(tick(&mut state, t0 + ms(2_000)), vec![]);
        assert_eq!(tick(&mut state, t0 + ms(2_200)), vec![FETCH]);
    }

    #[test]
    fn connection_restored() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + secs(1));
        fetch_failed(&mut state, Error::Unreachable, t0 + ms(1_200));
        tick(&mut state, t0 + ms(2_200));

        fetched(&mut state, paused(), t0 + ms(2_400));

        assert_eq!(stale_notice(&state), None);
        assert!(!track_view(&view_model(&state)).is_playing);
    }

    #[test]
    fn spotify_asks_the_application_to_slow_down() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + secs(1));
        let t1 = t0 + ms(1_200);

        fetch_failed(
            &mut state,
            Error::RateLimited {
                retry_after: secs(5),
            },
            t1,
        );

        assert_eq!(stale_notice(&state).as_deref(), STALE);
        assert_eq!(tick(&mut state, t1 + secs(1)), vec![]);
        assert_eq!(tick(&mut state, t1 + ms(4_999)), vec![]);
        assert_eq!(tick(&mut state, t1 + secs(5)), vec![FETCH]);
    }

    #[test]
    fn a_short_retry_after_keeps_the_normal_interval() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + secs(1));
        let t1 = t0 + ms(1_200);

        fetch_failed(
            &mut state,
            Error::RateLimited {
                retry_after: ms(100),
            },
            t1,
        );

        assert_eq!(tick(&mut state, t1 + ms(500)), vec![]);
        assert_eq!(tick(&mut state, t1 + secs(1)), vec![FETCH]);
    }

    #[test]
    fn window_shown_again_still_waits_as_long_as_spotify_asks() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + secs(1));
        let t1 = t0 + ms(1_200);
        fetch_failed(
            &mut state,
            Error::RateLimited {
                retry_after: secs(5),
            },
            t1,
        );
        visibility(&mut state, false);
        tick(&mut state, t1 + secs(2));

        assert_eq!(visibility(&mut state, true), vec![]);
        assert_eq!(tick(&mut state, t1 + secs(5)), vec![FETCH]);
    }
}

fn press(state: &mut State, message: Message) -> Vec<Effect> {
    update(state, message)
}

fn controls(state: &State) -> Controls {
    view_model(state).controls
}

mod play_and_pause {
    use super::*;

    #[test]
    fn pause() {
        let mut state = after_fetch(playing(), Instant::now());

        assert_eq!(
            press(&mut state, Message::PlayPausePressed),
            vec![Effect::SendCommand(Command::Pause)]
        );
    }

    #[test]
    fn resume() {
        let mut state = after_fetch(paused(), Instant::now());

        assert_eq!(
            press(&mut state, Message::PlayPausePressed),
            vec![Effect::SendCommand(Command::Play)]
        );
    }

    #[test]
    fn control_shows_the_available_action() {
        let state = after_fetch(playing(), Instant::now());
        assert_eq!(controls(&state).play_pause, PlayPauseAction::Pause);

        let state = after_fetch(paused(), Instant::now());
        assert_eq!(controls(&state).play_pause, PlayPauseAction::Play);
    }
}

mod next_and_previous {
    use super::*;

    #[test]
    fn next() {
        let mut state = after_fetch(playing(), Instant::now());

        assert_eq!(
            press(&mut state, Message::NextPressed),
            vec![Effect::SendCommand(Command::Next)]
        );
    }

    #[test]
    fn previous() {
        let mut state = after_fetch(playing(), Instant::now());

        assert_eq!(
            press(&mut state, Message::PreviousPressed),
            vec![Effect::SendCommand(Command::Previous)]
        );
    }
}

/// (play/pause, next, previous) enabled.
fn enabled(state: &State) -> (bool, bool, bool) {
    let c = controls(state);
    (c.play_pause_enabled, c.next_enabled, c.previous_enabled)
}

fn track_allowing(is_playing: bool, allowed: AllowedActions) -> Playback {
    match track(is_playing, secs(30), secs(380)) {
        Playback::Track {
            device,
            title,
            artists,
            album,
            duration,
            position,
            is_playing,
            ..
        } => Playback::Track {
            device,
            title,
            artists,
            album,
            duration,
            position,
            is_playing,
            allowed,
        },
        other => other,
    }
}

const ALL_PRESSES: [Message; 3] = [
    Message::PlayPausePressed,
    Message::NextPressed,
    Message::PreviousPressed,
];

mod controls_are_disabled_without_a_playable_target {
    use super::*;

    #[test]
    fn no_active_device() {
        let state = after_fetch(Playback::NoActiveDevice, Instant::now());

        assert_eq!(enabled(&state), (false, false, false));
    }

    #[test]
    fn nothing_to_show() {
        let playback = Playback::NothingToShow {
            device: "Desk".to_string(),
        };
        let state = after_fetch(playback, Instant::now());

        assert_eq!(enabled(&state), (false, false, false));
    }

    #[test]
    fn device_becomes_active() {
        let t0 = Instant::now();
        let mut state = after_fetch(Playback::NoActiveDevice, t0);
        tick(&mut state, t0 + secs(1));

        fetched(&mut state, playing(), t0 + ms(1_200));

        assert_eq!(enabled(&state), (true, true, true));
    }

    #[test]
    fn disabled_before_the_first_report() {
        assert_eq!(enabled(&State::new()), (false, false, false));
    }

    #[test]
    fn disabled_controls_send_nothing() {
        for playback in [
            Playback::NoActiveDevice,
            Playback::NothingToShow {
                device: "Desk".to_string(),
            },
        ] {
            let mut state = after_fetch(playback, Instant::now());
            for message in ALL_PRESSES {
                assert_eq!(press(&mut state, message), vec![]);
            }
        }
    }
}

mod controls_follow_what_spotify_allows {
    use super::*;

    #[test]
    fn skipping_not_allowed() {
        let allowed = AllowedActions {
            skip_next: false,
            ..all_allowed()
        };
        let mut state = after_fetch(track_allowing(true, allowed), Instant::now());

        assert_eq!(enabled(&state), (true, false, true));
        assert_eq!(press(&mut state, Message::NextPressed), vec![]);
    }

    #[test]
    fn skipping_back_not_allowed() {
        let allowed = AllowedActions {
            skip_previous: false,
            ..all_allowed()
        };
        let mut state = after_fetch(track_allowing(true, allowed), Instant::now());

        assert_eq!(enabled(&state), (true, true, false));
        assert_eq!(press(&mut state, Message::PreviousPressed), vec![]);
    }

    #[test]
    fn pausing_not_allowed_while_playing() {
        let allowed = AllowedActions {
            pause: false,
            ..all_allowed()
        };
        let mut state = after_fetch(track_allowing(true, allowed), Instant::now());

        assert_eq!(enabled(&state), (false, true, true));
        assert_eq!(press(&mut state, Message::PlayPausePressed), vec![]);
    }

    #[test]
    fn resuming_not_allowed_while_paused() {
        let allowed = AllowedActions {
            resume: false,
            ..all_allowed()
        };
        let mut state = after_fetch(track_allowing(false, allowed), Instant::now());

        assert_eq!(enabled(&state), (false, true, true));
        assert_eq!(press(&mut state, Message::PlayPausePressed), vec![]);
    }

    #[test]
    fn pausing_not_allowed_does_not_prevent_resuming() {
        let allowed = AllowedActions {
            pause: false,
            ..all_allowed()
        };
        let state = after_fetch(track_allowing(false, allowed), Instant::now());

        assert_eq!(enabled(&state), (true, true, true));
    }
}

fn command_succeeded(state: &mut State, at: Instant) -> Vec<Effect> {
    update(state, Message::CommandSucceeded { at })
}

fn karma_police() -> Playback {
    Playback::Track {
        device: "Kitchen speaker".to_string(),
        title: "Karma Police".to_string(),
        artists: vec!["Radiohead".to_string()],
        album: "OK Computer".to_string(),
        duration: secs(264),
        position: secs(0),
        is_playing: true,
        allowed: all_allowed(),
    }
}

mod commands_give_immediate_feedback {
    use super::*;

    #[test]
    fn pause_is_reflected_at_once() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(500));

        press(&mut state, Message::PlayPausePressed);

        let view = view_model(&state);
        assert!(!track_view(&view).is_playing);
        assert_eq!(track_view(&view).elapsed, ms(30_500));
        assert_eq!(view.controls.play_pause, PlayPauseAction::Play);
        tick(&mut state, t0 + ms(750));
        assert_eq!(elapsed(&state), ms(30_500), "elapsed time stops advancing");
    }

    #[test]
    fn resume_is_reflected_at_once() {
        let t0 = Instant::now();
        let mut state = after_fetch(paused(), t0);
        tick(&mut state, t0 + ms(500));

        press(&mut state, Message::PlayPausePressed);

        let view = view_model(&state);
        assert!(track_view(&view).is_playing);
        assert_eq!(view.controls.play_pause, PlayPauseAction::Pause);
        assert_eq!(track_view(&view).elapsed, secs(30));
        tick(&mut state, t0 + ms(750));
        assert_eq!(elapsed(&state), ms(30_250), "advances from the press");
    }

    #[test]
    fn a_second_press_toggles_from_the_expected_state() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(250));
        press(&mut state, Message::PlayPausePressed);
        press(&mut state, Message::PlayPausePressed);

        assert!(track_view(&view_model(&state)).is_playing);
        assert_eq!(
            command_succeeded(&mut state, t0 + ms(400)),
            vec![Effect::SendCommand(Command::Play)]
        );
    }

    #[test]
    fn fetch_is_due_as_soon_as_the_command_finishes() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(250));
        press(&mut state, Message::PlayPausePressed);

        assert_eq!(command_succeeded(&mut state, t0 + ms(400)), vec![FETCH]);
    }

    #[test]
    fn command_did_not_take_effect() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(250));
        press(&mut state, Message::PlayPausePressed);
        command_succeeded(&mut state, t0 + ms(400));

        fetched(&mut state, track(true, secs(31), secs(380)), t0 + ms(600));

        let view = view_model(&state);
        assert!(track_view(&view).is_playing);
        assert_eq!(view.controls.play_pause, PlayPauseAction::Pause);
        tick(&mut state, t0 + ms(1_600));
        assert_eq!(elapsed(&state), secs(32));
    }

    #[test]
    fn a_report_requested_before_the_command_finished_keeps_the_expectation() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        assert_eq!(tick(&mut state, t0 + secs(1)), vec![FETCH]);
        press(&mut state, Message::PlayPausePressed);

        fetched(&mut state, playing(), t0 + ms(1_100));

        assert!(!track_view(&view_model(&state)).is_playing);
    }

    #[test]
    fn a_report_requested_while_the_command_is_pending_keeps_the_expectation() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(250));
        press(&mut state, Message::PlayPausePressed);
        assert_eq!(tick(&mut state, t0 + secs(1)), vec![FETCH]);

        fetched(&mut state, playing(), t0 + ms(1_100));

        assert!(
            !track_view(&view_model(&state)).is_playing,
            "a report requested before the command finished does not replace the expectation"
        );
        assert_eq!(command_succeeded(&mut state, t0 + ms(1_200)), vec![FETCH]);
        fetched(&mut state, paused(), t0 + ms(1_400));
        assert!(!track_view(&view_model(&state)).is_playing);
    }

    #[test]
    fn command_finishing_while_a_fetch_is_in_flight_fetches_again_on_its_return() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        assert_eq!(tick(&mut state, t0 + secs(1)), vec![FETCH]);
        press(&mut state, Message::PlayPausePressed);

        assert_eq!(command_succeeded(&mut state, t0 + ms(1_100)), vec![]);
        assert_eq!(fetched(&mut state, playing(), t0 + ms(1_200)), vec![FETCH]);
        assert!(
            !track_view(&view_model(&state)).is_playing,
            "the older report does not replace the expectation"
        );

        fetched(&mut state, playing(), t0 + ms(1_400));
        assert!(track_view(&view_model(&state)).is_playing);
    }

    #[test]
    fn skip_is_confirmed() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(500));

        press(&mut state, Message::NextPressed);

        let view = view_model(&state);
        assert_eq!(
            track_view(&view).title,
            "Paranoid Android",
            "old track stays"
        );
        assert_eq!(track_view(&view).elapsed, Duration::ZERO, "position reset");

        assert_eq!(command_succeeded(&mut state, t0 + ms(700)), vec![FETCH]);
        fetched(&mut state, karma_police(), t0 + ms(900));
        assert_eq!(track_view(&view_model(&state)).title, "Karma Police");
    }

    #[test]
    fn previous_resets_the_position_until_spotify_reports() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(500));

        press(&mut state, Message::PreviousPressed);

        let view = view_model(&state);
        assert_eq!(track_view(&view).title, "Paranoid Android");
        assert_eq!(track_view(&view).elapsed, Duration::ZERO);
    }
}

mod commands_are_sent_in_order {
    use super::*;
    use crate::shared::Error;

    #[test]
    fn a_press_while_a_command_is_pending_waits_for_its_answer() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(250));

        assert_eq!(
            press(&mut state, Message::PlayPausePressed),
            vec![Effect::SendCommand(Command::Pause)]
        );
        assert_eq!(press(&mut state, Message::PlayPausePressed), vec![]);
        assert_eq!(press(&mut state, Message::NextPressed), vec![]);
    }

    #[test]
    fn queued_commands_are_sent_one_at_a_time_in_press_order() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(250));
        press(&mut state, Message::PlayPausePressed);
        press(&mut state, Message::PlayPausePressed);
        press(&mut state, Message::NextPressed);

        assert_eq!(
            command_succeeded(&mut state, t0 + ms(400)),
            vec![Effect::SendCommand(Command::Play)]
        );
        assert_eq!(
            command_succeeded(&mut state, t0 + ms(500)),
            vec![Effect::SendCommand(Command::Next)]
        );
        assert_eq!(command_succeeded(&mut state, t0 + ms(600)), vec![FETCH]);
    }

    #[test]
    fn a_failed_command_drops_the_commands_queued_behind_it() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + ms(250));
        press(&mut state, Message::PlayPausePressed);
        press(&mut state, Message::PlayPausePressed);

        assert_eq!(
            command_failed(&mut state, Error::Unreachable, t0 + ms(400)),
            vec![FETCH]
        );
        assert_eq!(
            fetched(&mut state, playing(), t0 + ms(600)),
            vec![],
            "the queued play is never sent"
        );
    }
}

fn command_failed(state: &mut State, error: crate::shared::Error, at: Instant) -> Vec<Effect> {
    update(state, Message::CommandFailed { error, at })
}

fn error_message(state: &State) -> Option<String> {
    view_model(state).error
}

/// Playing at t0, paused by the user at t0 + 250 ms; the command is in flight.
fn pause_sent(t0: Instant) -> State {
    let mut state = after_fetch(playing(), t0);
    tick(&mut state, t0 + ms(250));
    press(&mut state, Message::PlayPausePressed);
    state
}

mod command_failures_are_reported {
    use super::*;
    use crate::shared::Error;

    const PREMIUM: Option<&str> = Some("Controlling playback requires Spotify Premium");

    #[test]
    fn account_without_premium() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);

        let effects = command_failed(&mut state, Error::PremiumRequired, t0 + ms(400));

        assert_eq!(error_message(&state).as_deref(), PREMIUM);
        assert_eq!(effects, vec![FETCH], "then shows the state Spotify reports");
        assert!(
            track_view(&view_model(&state)).is_playing,
            "expectation dropped"
        );
    }

    #[test]
    fn active_device_disappeared() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);

        command_failed(&mut state, Error::DeviceUnavailable, t0 + ms(400));
        assert_eq!(
            error_message(&state).as_deref(),
            Some("The device is no longer available")
        );

        fetched(&mut state, Playback::NoActiveDevice, t0 + ms(600));
        assert_eq!(
            view_model(&state).content,
            Content::NoActiveDevice {
                message: "No active device".to_string()
            }
        );
    }

    #[test]
    fn network_unreachable() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);

        command_failed(&mut state, Error::Unreachable, t0 + ms(400));

        assert_eq!(
            error_message(&state).as_deref(),
            Some("Spotify could not be reached")
        );
        let view = view_model(&state);
        assert!(
            track_view(&view).is_playing,
            "back to the last reported state"
        );
        assert_eq!(track_view(&view).elapsed, ms(30_400));
    }

    #[test]
    fn other_failures_name_a_generic_cause() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);

        command_failed(&mut state, Error::Other, t0 + ms(400));

        assert_eq!(
            error_message(&state).as_deref(),
            Some("Spotify could not carry out the command")
        );
    }

    #[test]
    fn a_rate_limited_command_delays_the_next_fetch() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);
        let t1 = t0 + ms(400);

        let effects = command_failed(
            &mut state,
            Error::RateLimited {
                retry_after: secs(4),
            },
            t1,
        );

        assert_eq!(effects, vec![]);
        assert_eq!(
            error_message(&state).as_deref(),
            Some("Spotify asked Encore to slow down; try again in a moment")
        );
        assert_eq!(tick(&mut state, t1 + ms(3_999)), vec![]);
        assert_eq!(tick(&mut state, t1 + secs(4)), vec![FETCH]);
    }

    #[test]
    fn user_stays_on_the_same_view() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);

        let effects = command_failed(&mut state, Error::PremiumRequired, t0 + ms(400));

        assert!(!effects.contains(&Effect::SessionEnded));
        assert_eq!(track_view(&view_model(&state)).title, "Paranoid Android");
    }

    #[test]
    fn message_cleared_by_a_later_successful_command() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);
        command_failed(&mut state, Error::Unreachable, t0 + ms(400));
        fetched(&mut state, playing(), t0 + ms(600));

        press(&mut state, Message::PlayPausePressed);
        assert_eq!(
            error_message(&state).as_deref(),
            Some("Spotify could not be reached"),
            "kept until the command succeeds"
        );
        command_succeeded(&mut state, t0 + ms(800));

        assert_eq!(error_message(&state), None);
    }

    #[test]
    fn message_cleared_after_10_seconds() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);
        let t1 = t0 + ms(400);
        command_failed(&mut state, Error::PremiumRequired, t1);

        tick(&mut state, t1 + ms(9_999));
        assert_eq!(error_message(&state).as_deref(), PREMIUM);
        tick(&mut state, t1 + secs(10));
        assert_eq!(error_message(&state), None);
    }

    #[test]
    fn a_new_failure_restarts_the_10_seconds() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);
        let t1 = t0 + ms(400);
        command_failed(&mut state, Error::Unreachable, t1);
        tick(&mut state, t1 + secs(5));
        press(&mut state, Message::PlayPausePressed);

        command_failed(&mut state, Error::PremiumRequired, t1 + secs(6));

        tick(&mut state, t1 + secs(15));
        assert_eq!(error_message(&state).as_deref(), PREMIUM);
        tick(&mut state, t1 + secs(16));
        assert_eq!(error_message(&state), None);
    }

    #[test]
    fn session_ended_during_a_command() {
        let t0 = Instant::now();
        let mut state = pause_sent(t0);

        let effects = command_failed(&mut state, Error::SessionEnded, t0 + ms(400));

        assert_eq!(effects, vec![Effect::SessionEnded]);
    }

    #[test]
    fn session_ended_during_a_fetch() {
        let t0 = Instant::now();
        let mut state = after_fetch(playing(), t0);
        tick(&mut state, t0 + secs(1));

        let effects = fetch_failed(&mut state, Error::SessionEnded, t0 + ms(1_200));

        assert_eq!(effects, vec![Effect::SessionEnded]);
    }
}
