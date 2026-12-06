//! Throwaway spike (see the GitHub issue "spike: librespot with a user-supplied Client ID").
//!
//! Question: can librespot play a track through the computer's sound output
//! when authenticated with an OAuth token obtained through PKCE with the
//! user's own Client ID?
//!
//! Usage:
//!   cargo run --features audio -- <CLIENT_ID> [spotify:track:<id>]
//!
//! The Spotify app behind CLIENT_ID must list this redirect URI:
//!   http://127.0.0.1:8898/callback

use std::{env, process::ExitCode};

use librespot_core::{
    SpotifyUri, authentication::Credentials, config::SessionConfig, session::Session,
};
use librespot_oauth::OAuthClientBuilder;

const REDIRECT_URI: &str = "http://127.0.0.1:8898/callback";
const SCOPES: &[&str] = &["streaming"];
const DEFAULT_TRACK: &str = "spotify:track:4uLU6hMCjMI75M1A2tKUQC";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let Some(client_id) = args.get(1) else {
        eprintln!("usage: {} <CLIENT_ID> [spotify:track:<id>]", args[0]);
        return ExitCode::FAILURE;
    };
    let track = args.get(2).map_or(DEFAULT_TRACK, String::as_str);

    // Step 1: OAuth (blocking, so it runs before the async runtime starts).
    println!("[1/3] OAuth with your Client ID; a browser window opens...");
    let token = match OAuthClientBuilder::new(client_id, REDIRECT_URI, SCOPES.to_vec())
        .open_in_browser()
        .build()
        .and_then(|client| client.get_access_token())
    {
        Ok(token) => token,
        Err(err) => {
            eprintln!("FAIL at step 1 (OAuth): {err}");
            return ExitCode::FAILURE;
        }
    };
    println!("      ok, scopes granted: {:?}", token.scopes);

    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    runtime.block_on(run(client_id.clone(), token.access_token, track.to_owned()))
}

async fn run(client_id: String, access_token: String, track: String) -> ExitCode {
    // Step 2: open a librespot session with that token and that Client ID.
    println!("[2/3] Connecting a librespot session...");
    let session_config = SessionConfig {
        client_id,
        ..SessionConfig::default()
    };
    let session = Session::new(session_config, None);
    if let Err(err) = session
        .connect(Credentials::with_access_token(access_token), false)
        .await
    {
        eprintln!("FAIL at step 2 (session): {err}");
        return ExitCode::FAILURE;
    }
    println!("      ok, signed in as {}", session.username());

    play(session, &track).await
}

#[cfg(feature = "audio")]
async fn play(session: Session, track: &str) -> ExitCode {
    use librespot_playback::{
        audio_backend,
        config::{AudioFormat, PlayerConfig},
        mixer::NoOpVolume,
        player::Player,
    };

    // Step 3: play one track on the default sound output.
    println!("[3/3] Playing {track} (Ctrl+C to stop)...");
    let uri = match SpotifyUri::from_uri(track) {
        Ok(uri) => uri,
        Err(err) => {
            eprintln!("FAIL at step 3 (bad track URI): {err}");
            return ExitCode::FAILURE;
        }
    };
    let backend = audio_backend::find(None).expect("an audio backend");
    let player = Player::new(
        PlayerConfig::default(),
        session,
        Box::new(NoOpVolume),
        move || backend(None, AudioFormat::default()),
    );
    player.load(uri, true, 0);
    player.await_end_of_track().await;
    println!("      track ended. If you heard it, the spike succeeded.");
    ExitCode::SUCCESS
}

#[cfg(not(feature = "audio"))]
async fn play(_session: Session, _track: &str) -> ExitCode {
    let _ = SpotifyUri::from_uri;
    println!("[3/3] Skipped: built without `--features audio` (needs alsa-devel).");
    ExitCode::SUCCESS
}
