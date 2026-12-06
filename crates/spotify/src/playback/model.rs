//! Translation of `rspotify` playback models into `core`'s [`Playback`].

use std::time::Duration;

use encore_core::playback::{AllowedActions, Playback};
use rspotify::model::{Actions, CurrentPlaybackContext, DisallowKey, PlayableItem};

/// Translates what `current_playback` returned. `None` (no playback reported) and a
/// device that is not active both mean there is no Active Device; anything other than a
/// track (an episode, an ad, nothing loaded) collapses into `NothingToShow`.
pub(crate) fn to_playback(context: Option<CurrentPlaybackContext>) -> Playback {
    let Some(context) = context.filter(|context| context.device.is_active) else {
        return Playback::NoActiveDevice;
    };
    let device = context.device.name;
    match context.item {
        Some(PlayableItem::Track(track)) => Playback::Track {
            device,
            title: track.name,
            artists: track
                .artists
                .into_iter()
                .map(|artist| artist.name)
                .collect(),
            album: track.album.name,
            duration: to_std_duration(track.duration),
            position: context.progress.map_or(Duration::ZERO, to_std_duration),
            is_playing: context.is_playing,
            allowed: allowed_actions(&context.actions),
        },
        Some(PlayableItem::Unknown(item)) => match LenientTrack::from_item(item) {
            Some(track) => Playback::Track {
                device,
                title: track.name,
                artists: track
                    .artists
                    .into_iter()
                    .map(|artist| artist.name)
                    .collect(),
                album: track.album.name,
                duration: Duration::from_millis(track.duration_ms),
                position: context.progress.map_or(Duration::ZERO, to_std_duration),
                is_playing: context.is_playing,
                allowed: allowed_actions(&context.actions),
            },
            None => Playback::NothingToShow { device },
        },
        _ => Playback::NothingToShow { device },
    }
}

/// The few track fields Encore shows. `rspotify` falls back to `PlayableItem::Unknown`
/// when Spotify omits a field it still requires (Spotify removes fields over time), so
/// a track is read again here with only what Encore needs.
#[derive(serde::Deserialize)]
struct LenientTrack {
    r#type: String,
    name: String,
    artists: Vec<LenientName>,
    album: LenientName,
    duration_ms: u64,
}

#[derive(serde::Deserialize)]
struct LenientName {
    name: String,
}

impl LenientTrack {
    fn from_item(item: serde_json::Value) -> Option<Self> {
        serde_json::from_value::<Self>(item)
            .ok()
            .filter(|track| track.r#type == "track")
    }
}

fn allowed_actions(actions: &Actions) -> AllowedActions {
    let allowed = |key| !actions.disallows.contains(&key);
    AllowedActions {
        pause: allowed(DisallowKey::Pausing),
        resume: allowed(DisallowKey::Resuming),
        skip_next: allowed(DisallowKey::SkippingNext),
        skip_previous: allowed(DisallowKey::SkippingPrev),
    }
}

/// A negative span, which Spotify should never report, becomes zero.
fn to_std_duration(span: chrono::TimeDelta) -> Duration {
    span.to_std().unwrap_or(Duration::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use encore_core::playback::{AllowedActions, Playback};
    use rspotify::model::{CurrentPlaybackContext, PlayableItem};
    use serde_json::{Value, json};
    use std::time::Duration;

    const ALL_ALLOWED: AllowedActions = AllowedActions {
        pause: true,
        resume: true,
        skip_next: true,
        skip_previous: true,
    };

    fn device(is_active: bool) -> Value {
        json!({
            "id": "d1", "is_active": is_active, "is_private_session": false,
            "is_restricted": false, "name": "Kitchen speaker", "type": "Speaker",
            "volume_percent": 40
        })
    }

    fn artist(name: &str) -> Value {
        json!({ "external_urls": {}, "href": null, "id": null, "name": name })
    }

    fn track(artists: &[&str]) -> Value {
        json!({
            "album": {
                "album_type": "album", "artists": [artist("Someone")], "external_urls": {},
                "href": null, "id": null, "images": [], "name": "Album Name"
            },
            "artists": artists.iter().map(|name| artist(name)).collect::<Vec<_>>(),
            "disc_number": 1, "duration_ms": 215000, "explicit": false,
            "external_ids": {}, "external_urls": {}, "href": null, "id": null,
            "is_local": false, "name": "Track Title", "preview_url": null,
            "track_number": 3, "type": "track"
        })
    }

    fn episode() -> Value {
        json!({
            "audio_preview_url": null, "description": "", "duration_ms": 1800000,
            "explicit": false, "external_urls": {},
            "href": "https://api.spotify.com/v1/episodes/512ojhOuo1ktJprKbVcKyQ",
            "id": "512ojhOuo1ktJprKbVcKyQ", "images": [], "is_externally_hosted": false,
            "is_playable": true, "language": "en", "languages": ["en"],
            "name": "An Episode", "release_date": "2026-01-01",
            "release_date_precision": "day", "resume_point": null,
            "show": {
                "copyrights": [], "description": "", "explicit": false, "external_urls": {},
                "href": "https://api.spotify.com/v1/shows/38bS44xjbVVZ3No3ByF1dJ",
                "id": "38bS44xjbVVZ3No3ByF1dJ", "images": [], "is_externally_hosted": false,
                "languages": ["en"], "media_type": "audio", "name": "A Show", "publisher": "P"
            },
            "type": "episode"
        })
    }

    fn context(
        device: Value,
        item: Value,
        playing_type: &str,
        is_playing: bool,
        progress_ms: Value,
        disallows: Value,
    ) -> CurrentPlaybackContext {
        serde_json::from_value(json!({
            "device": device, "repeat_state": "off", "shuffle_state": false,
            "context": null, "timestamp": 1_765_000_000_000_i64,
            "progress_ms": progress_ms, "is_playing": is_playing, "item": item,
            "currently_playing_type": playing_type,
            "actions": { "disallows": disallows }
        }))
        .unwrap()
    }

    fn playing_track(artists: &[&str]) -> CurrentPlaybackContext {
        context(
            device(true),
            track(artists),
            "track",
            true,
            json!(42000),
            json!({}),
        )
    }

    #[test]
    fn track_is_translated() {
        let playback = to_playback(Some(playing_track(&["Artist One"])));

        assert_eq!(
            playback,
            Playback::Track {
                device: "Kitchen speaker".to_owned(),
                title: "Track Title".to_owned(),
                artists: vec!["Artist One".to_owned()],
                album: "Album Name".to_owned(),
                duration: Duration::from_millis(215_000),
                position: Duration::from_millis(42_000),
                is_playing: true,
                allowed: ALL_ALLOWED,
            }
        );
    }

    /// Spotify removes fields from its track object over time (for example
    /// `external_ids`), which `rspotify` may still require; the track must still be shown.
    #[test]
    fn a_track_missing_fields_rspotify_requires_is_still_translated() {
        let mut item = track(&["Artist One", "Artist Two"]);
        let object = item.as_object_mut().unwrap();
        for removed in [
            "external_ids",
            "external_urls",
            "disc_number",
            "explicit",
            "is_local",
        ] {
            object.remove(removed);
        }
        let reported = context(device(true), item, "track", true, json!(42000), json!({}));
        assert!(
            matches!(reported.item, Some(PlayableItem::Unknown(_))),
            "precondition: rspotify no longer parses this as a track"
        );

        assert_eq!(
            to_playback(Some(reported)),
            Playback::Track {
                device: "Kitchen speaker".to_owned(),
                title: "Track Title".to_owned(),
                artists: vec!["Artist One".to_owned(), "Artist Two".to_owned()],
                album: "Album Name".to_owned(),
                duration: Duration::from_millis(215_000),
                position: Duration::from_millis(42_000),
                is_playing: true,
                allowed: ALL_ALLOWED,
            }
        );
    }

    #[test]
    fn an_unparsed_item_that_is_not_a_track_shows_nothing() {
        let item = json!({ "type": "something_new", "name": "?" });
        let reported = context(device(true), item, "unknown", true, json!(0), json!({}));

        assert_eq!(
            to_playback(Some(reported)),
            Playback::NothingToShow {
                device: "Kitchen speaker".to_owned()
            }
        );
    }

    #[test]
    fn several_artists_keep_their_order() {
        let playback = to_playback(Some(playing_track(&["Zed", "Alpha", "Mid"])));

        let Playback::Track { artists, .. } = playback else {
            panic!("expected a track, got {playback:?}");
        };
        assert_eq!(artists, ["Zed", "Alpha", "Mid"]);
    }

    #[test]
    fn paused_track_is_not_playing() {
        let paused = context(
            device(true),
            track(&["A"]),
            "track",
            false,
            json!(1000),
            json!({}),
        );

        let Playback::Track { is_playing, .. } = to_playback(Some(paused)) else {
            panic!("expected a track");
        };
        assert!(!is_playing);
    }

    #[test]
    fn missing_or_negative_progress_is_zero() {
        let missing = context(
            device(true),
            track(&["A"]),
            "track",
            true,
            Value::Null,
            json!({}),
        );
        let negative = context(
            device(true),
            track(&["A"]),
            "track",
            true,
            json!(-5),
            json!({}),
        );

        for playback in [to_playback(Some(missing)), to_playback(Some(negative))] {
            let Playback::Track { position, .. } = playback else {
                panic!("expected a track");
            };
            assert_eq!(position, Duration::ZERO);
        }
    }

    #[test]
    fn episode_is_nothing_to_show() {
        let listening = context(
            device(true),
            episode(),
            "episode",
            true,
            json!(0),
            json!({}),
        );
        assert!(matches!(listening.item, Some(PlayableItem::Episode(_))));

        assert_eq!(
            to_playback(Some(listening)),
            Playback::NothingToShow {
                device: "Kitchen speaker".to_owned()
            }
        );
    }

    #[test]
    fn nothing_loaded_or_an_ad_is_nothing_to_show() {
        let empty = context(
            device(true),
            Value::Null,
            "unknown",
            false,
            Value::Null,
            json!({}),
        );
        let ad = context(device(true), Value::Null, "ad", true, json!(0), json!({}));

        for playback in [to_playback(Some(empty)), to_playback(Some(ad))] {
            assert_eq!(
                playback,
                Playback::NothingToShow {
                    device: "Kitchen speaker".to_owned()
                }
            );
        }
    }

    #[test]
    fn no_playback_reported_is_no_active_device() {
        assert_eq!(to_playback(None), Playback::NoActiveDevice);
    }

    #[test]
    fn a_device_that_is_not_active_is_no_active_device() {
        let inactive = context(
            device(false),
            track(&["A"]),
            "track",
            false,
            json!(0),
            json!({}),
        );

        assert_eq!(to_playback(Some(inactive)), Playback::NoActiveDevice);
    }

    #[test]
    fn disallowed_actions_are_not_allowed() {
        let restricted = context(
            device(true),
            track(&["A"]),
            "track",
            true,
            json!(0),
            json!({ "pausing": true, "skipping_prev": true, "skipping_next": false, "seeking": true }),
        );

        let Playback::Track { allowed, .. } = to_playback(Some(restricted)) else {
            panic!("expected a track");
        };
        assert_eq!(
            allowed,
            AllowedActions {
                pause: false,
                resume: true,
                skip_next: true,
                skip_previous: false,
            }
        );
    }

    #[test]
    fn resuming_disallowed_is_not_allowed() {
        let restricted = context(
            device(true),
            track(&["A"]),
            "track",
            false,
            json!(0),
            json!({ "resuming": true }),
        );

        let Playback::Track { allowed, .. } = to_playback(Some(restricted)) else {
            panic!("expected a track");
        };
        assert!(!allowed.resume);
        assert!(allowed.pause);
    }
}
