# Proposal

## Why

Encore has no code yet. Before investing in browsing features or in the Local Device, we need a walking skeleton that proves every layer works together: a native window, sign-in against Spotify with the user's own Client ID, reading playback state, and sending playback commands. It is the smallest thing that is useful on its own, as a Remote Control for whichever Device is already playing.

## What Changes

- Create the Cargo workspace (`core`, `spotify`, `app`), licence files and toolchain pin.
- Add a first-run screen where the user pastes their Client ID and is told which redirect URI to register in the Spotify Developer Dashboard.
- Add sign-in through the system browser (Authorization Code with PKCE, loopback redirect), a session that survives restarts, and sign-out.
- Add a now-playing view showing the current track, its artists, album, and playback progress on the Active Device, kept fresh without user action.
- Add play, pause, next and previous commands targeting the Active Device.
- Add an explicit "No active device" state in which playback controls are disabled.

Out of scope for this change:

- Any audio output from Encore itself (the Local Device comes with `add-local-playback`).
- Listing Devices, choosing one, or transferring playback (`add-device-selection`).
- Seek, volume, shuffle, repeat and album artwork (`add-playback-extras`).
- Library, playlists, search, queue, settings screen, keyboard shortcuts.
- Verified macOS behaviour: the code must not prevent a macOS build, but only Linux is verified.

## Capabilities

### New Capabilities

- `authentication` (domain `session`): supplying a Client ID, signing in and out of a Spotify account, and keeping the session across restarts.
- `now-playing` (domain `playback`): showing what is playing on the Active Device and how fresh that information must be.
- `playback-control` (domain `playback`): commands that steer playback on the Active Device, and when they are available.

### Modified Capabilities

None. There are no existing specs.

## Impact

- **Code**: new workspace with three crates; no existing code is touched.
- **Dependencies**: `iced` (GUI), `rspotify` (Web API and PKCE), `keyring` (token storage), `tokio` (async runtime), `open` or equivalent (launching the browser), `directories` or equivalent (config path). All must be compatible with MIT OR Apache-2.0.
- **External systems**: Spotify Accounts service and Web API. Each user needs a Spotify Premium account for playback commands and their own app in the Spotify Developer Dashboard with the redirect URI `http://127.0.0.1:8898/callback` registered.
- **Local system**: a config file holding the Client ID under the platform config directory; a keyring entry holding the refresh token; a short-lived listener on `127.0.0.1:8898` during sign-in.
- **Structure**: first change to follow `docs/domains.md`; it creates the `session`, `playback`, `shared` and `shell` modules and the architecture test that keeps the rules.
- **Roadmap**: tracked by the GitHub issue "add-remote-control-skeleton", closed when the change is archived.
