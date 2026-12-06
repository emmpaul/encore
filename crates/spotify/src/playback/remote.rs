//! The two Web API operations of the `playback` domain: fetch the playback state, and
//! send a command to the Active Device.

use encore_core::playback::{Command, Playback};
use encore_core::shared::Error;
use rspotify::clients::OAuthClient;
use rspotify::model::AdditionalType;

use super::model::to_playback;
use crate::shared::Connection;

pub(crate) async fn fetch_playback(connection: &Connection) -> Result<Playback, Error> {
    let context = connection
        .call(|client| async move {
            client
                .current_playback(None, None::<Vec<&AdditionalType>>)
                .await
        })
        .await?;
    Ok(to_playback(context))
}

/// Sends `command` to the Active Device (no device is named).
pub(crate) async fn send_command(connection: &Connection, command: Command) -> Result<(), Error> {
    connection
        .call(|client| async move {
            match command {
                Command::Play => client.resume_playback(None, None).await,
                Command::Pause => client.pause_playback(None).await,
                Command::Next => client.next_track(None).await,
                Command::Previous => client.previous_track(None).await,
            }
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::stub::{Stub, response};
    use crate::shared::{Connection, Endpoints, Persist, new_client};
    use encore_core::playback::{Command, Playback};
    use encore_core::shared::Error;
    use rspotify::Token;
    use std::sync::Arc;

    async fn connected(api: &Stub) -> Connection {
        let endpoints = Endpoints {
            api: api.url("v1/"),
            auth: "http://127.0.0.1:1/".to_owned(),
        };
        let client = new_client("id", "http://127.0.0.1:8898/callback", &endpoints);
        *client.token.lock().await.unwrap() = Some(Token {
            access_token: "access".to_owned(),
            expires_at: Some(chrono::Utc::now() + chrono::TimeDelta::seconds(3600)),
            refresh_token: Some("refresh".to_owned()),
            ..Token::default()
        });
        let persist: Persist = Arc::new(|_: &str| {});
        Connection::new(client, persist)
    }

    const PLAYING: &str = r#"{
        "device": {"id": "d1", "is_active": true, "is_private_session": false,
                   "is_restricted": false, "name": "Desk", "type": "Computer",
                   "volume_percent": 50},
        "repeat_state": "off", "shuffle_state": false, "context": null,
        "timestamp": 1765000000000, "progress_ms": 1000, "is_playing": true,
        "item": null, "currently_playing_type": "ad", "actions": {"disallows": {}}
    }"#;

    #[tokio::test]
    async fn fetch_reads_the_player_state() {
        let api = Stub::serve(vec![response(
            "200 OK",
            &[("Content-Type", "application/json")],
            PLAYING,
        )])
        .await;

        let playback = fetch_playback(&connected(&api).await).await;

        assert_eq!(
            playback,
            Ok(Playback::NothingToShow {
                device: "Desk".to_owned()
            })
        );
        let requests = api.requests();
        assert_eq!(requests[0].method, "GET");
        assert!(
            requests[0].target.starts_with("/v1/me/player"),
            "{}",
            requests[0].target
        );
        assert!(
            !requests[0].target.starts_with("/v1/me/player/"),
            "{}",
            requests[0].target
        );
    }

    #[tokio::test]
    async fn fetch_with_no_content_is_no_active_device() {
        let api = Stub::serve(vec![response("204 No Content", &[], "")]).await;

        let playback = fetch_playback(&connected(&api).await).await;

        assert_eq!(playback, Ok(Playback::NoActiveDevice));
    }

    #[tokio::test]
    async fn fetch_translates_a_failure() {
        let api = Stub::serve(vec![response("401 Unauthorized", &[], "")]).await;

        let playback = fetch_playback(&connected(&api).await).await;

        assert_eq!(playback, Err(Error::SessionEnded));
    }

    #[tokio::test]
    async fn each_command_goes_to_its_endpoint() {
        for (command, method, path) in [
            (Command::Play, "PUT", "/v1/me/player/play"),
            (Command::Pause, "PUT", "/v1/me/player/pause"),
            (Command::Next, "POST", "/v1/me/player/next"),
            (Command::Previous, "POST", "/v1/me/player/previous"),
        ] {
            let api = Stub::serve(vec![response("204 No Content", &[], "")]).await;

            let sent = send_command(&connected(&api).await, command).await;

            assert_eq!(sent, Ok(()), "{command:?}");
            let requests = api.requests();
            assert_eq!(requests[0].method, method, "{command:?}");
            assert_eq!(requests[0].target, path, "{command:?}");
        }
    }

    #[tokio::test]
    async fn a_command_without_premium_requires_premium() {
        let api = Stub::serve(vec![response(
            "403 Forbidden",
            &[("Content-Type", "application/json")],
            r#"{"error":{"status":403,"message":"Player command failed: Premium required","reason":"PREMIUM_REQUIRED"}}"#,
        )])
        .await;

        let sent = send_command(&connected(&api).await, Command::Pause).await;

        assert_eq!(sent, Err(Error::PremiumRequired));
    }
}

#[cfg(test)]
mod send {
    use super::*;

    fn assert_send<T: Send>(_: T) {}

    /// The adapters run inside tasks spawned on a multi-threaded runtime.
    #[test]
    fn futures_are_send() {
        let check = |connection: &Connection| {
            assert_send(fetch_playback(connection));
            assert_send(send_command(connection, Command::Pause));
        };
        let _ = check;
    }
}
