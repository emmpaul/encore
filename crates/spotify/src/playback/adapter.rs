//! The real `playback::Port`, on the Connection the session adapter established.

use encore_core::playback::{Command, Playback, Port};
use encore_core::shared::Error;

use super::remote::{fetch_playback, send_command};
use crate::shared::{Connection, Slot};

/// Fetches the playback state and sends commands to the Active Device.
pub struct PlaybackAdapter {
    slot: Slot,
}

impl PlaybackAdapter {
    pub(crate) fn new(slot: Slot) -> Self {
        Self { slot }
    }

    #[cfg(test)]
    pub(crate) fn slot(&self) -> &Slot {
        &self.slot
    }

    /// The current Connection; without one there is no Session.
    async fn connection(&self) -> Result<Connection, Error> {
        self.slot.read().await.clone().ok_or(Error::SessionEnded)
    }
}

impl Port for PlaybackAdapter {
    async fn fetch_playback(&self) -> Result<Playback, Error> {
        fetch_playback(&self.connection().await?).await
    }

    async fn send_command(&self, command: Command) -> Result<(), Error> {
        send_command(&self.connection().await?, command).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::stub::{Stub, response};
    use crate::shared::{Connection, Endpoints, Persist, Slot, new_client};
    use encore_core::playback::{Command, Playback, Port};
    use encore_core::shared::Error;
    use rspotify::Token;
    use std::sync::Arc;

    async fn connection_to(api: &Stub) -> Connection {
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

    #[tokio::test]
    async fn without_a_session_fetching_reports_the_session_ended() {
        let adapter = PlaybackAdapter::new(Slot::default());

        assert_eq!(adapter.fetch_playback().await, Err(Error::SessionEnded));
    }

    #[tokio::test]
    async fn without_a_session_a_command_reports_the_session_ended() {
        let adapter = PlaybackAdapter::new(Slot::default());

        assert_eq!(
            adapter.send_command(Command::Pause).await,
            Err(Error::SessionEnded)
        );
    }

    #[tokio::test]
    async fn fetching_uses_the_connection_in_the_slot() {
        let api = Stub::serve(vec![response("204 No Content", &[], "")]).await;
        let slot = Slot::default();
        *slot.write().await = Some(connection_to(&api).await);
        let adapter = PlaybackAdapter::new(slot);

        assert_eq!(adapter.fetch_playback().await, Ok(Playback::NoActiveDevice));
        assert_eq!(api.requests().len(), 1);
    }

    #[tokio::test]
    async fn a_command_uses_the_connection_in_the_slot() {
        let api = Stub::serve(vec![response("204 No Content", &[], "")]).await;
        let slot = Slot::default();
        *slot.write().await = Some(connection_to(&api).await);
        let adapter = PlaybackAdapter::new(slot);

        assert_eq!(adapter.send_command(Command::Next).await, Ok(()));
        assert_eq!(api.requests()[0].target, "/v1/me/player/next");
    }

    #[test]
    fn the_adapter_can_be_shared_across_threads() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<PlaybackAdapter>();
    }
}
