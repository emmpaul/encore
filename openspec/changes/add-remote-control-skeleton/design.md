# Design

## Context

The repository holds no application code: only OpenSpec planning files, `GLOSSARY.md`, `docs/adr/0001-iced-for-the-gui.md`, `docs/domains.md`, and a throwaway spike under `spikes/` that is unrelated to this change. See `proposal.md` for motivation and the three spec deltas for required behaviour.

Constraints that shape the approach:

- `iced` is the GUI toolkit (ADR 0001). Its Elm-style loop is `update(state, message)` plus asynchronous tasks and subscriptions.
- The Spotify Web API has no push channel, so playback state is polled.
- Work is strict TDD against fake adapters; no automated test may contact Spotify.
- Linux (KDE Plasma, Wayland) is the verified platform. Nothing may prevent a macOS build.
- The machine has no audio or TLS development headers installed. This change needs none, and should keep it that way.

## Goals / Non-Goals

**Goals:**

- All behaviour in the specs is decided by pure code in `core` that can be tested without a window, a runtime, a network or a clock.
- `rspotify`, `keyring` and the browser are replaceable without touching `core`.
- The structure of `docs/domains.md` is in place and guarded from the first commit, so later changes add domains instead of reshaping the code.
- The Local Device can arrive later (`add-local-playback`) as a second adapter and a new `devices` domain, without changing `playback`'s interface.

**Non-Goals:**

- A general-purpose Spotify client library. `spotify` exposes only what `core` asks for.
- A visual design. Layout is functional; styling is deferred.
- Reducing API traffic beyond what the freshness requirement and rate limiting demand.

## Decisions

### 1. Workspace layout follows `docs/domains.md`

```
Cargo.toml            # [workspace], members = crates/*, exclude = spikes
rust-toolchain.toml   # stable
crates/
  core/     -> package encore-core     (no iced, no tokio, no network)
    src/session/  src/playback/  src/shared/  src/shell.rs
  spotify/  -> package encore-spotify  (rspotify, keyring, loopback listener, config file)
    src/session/  src/playback/
  app/      -> package encore-app, binary `encore` (iced, wiring)
    src/session/  src/playback/
tests/architecture/   # workspace-level test that keeps the structural rules
```

This change touches two domains, `session` (capability `authentication`) and `playback` (capabilities `now-playing` and `playback-control`), plus `shared` and `shell`.

It bends one rule of `docs/domains.md`, and updates that file accordingly. Rule 2 said `shared/` holds types only. The `playback` adapter needs the authenticated Spotify client that the `session` adapter creates, signs in, restores and refreshes. Rule 1 forbids `spotify::playback` from importing `spotify::session`, and passing the client through `app` would leak `rspotify` types into `app` (rule 7). So `encore-spotify` gets a `shared/` module holding exactly the connection (client construction, explicit token refresh, keyring store) and the extraction of `rspotify` errors into the shared error enum. It holds no decision about what the user sees. Rule 2 now allows this for `spotify` only. In `core`, `shared/` remains types only.

Tokens are refreshed explicitly before each API call, with `rspotify`'s automatic refresh and token callback turned off. With the callback, a failed keyring write would fail the sign-in, which the spec forbids. `rspotify`'s refresh also drops the refresh token when Spotify does not send a new one.

*Alternative considered*: a single crate with modules. Rejected because a crate boundary is the only thing the compiler enforces between layers.

*Alternative considered*: one crate per domain. Rejected: with two domains it multiplies manifests for no gain, and domains do not vary independently of the layer they sit in.

### 2. Each domain in `core` is a pure state machine behind one small interface

`core::session` and `core::playback` each expose exactly the interface defined in `docs/domains.md`: `State`, `Message`, `Effect`, `update`, `view_model`, and one port trait.

```
fn update(state: &mut State, message: Message) -> Vec<Effect>
```

- **`session`**: state is the current screen (`Starting`, `FirstRun`, `SignIn`, `WaitingForBrowser`, `SignedIn`) with the Client ID and any message to show. Effects: `LoadClientId`, `SaveClientId`, `RestoreSession`, `StartSignIn`, `CancelSignIn`, `SignOut`, `DiscardCredentials`.
  - `DiscardCredentials` is returned when Spotify refuses the stored credentials, at launch or during use. `core` decides when credentials are discarded, and the adapter only carries the effect out (rule 5). It is separate from `SignOut` because the outcome of a sign-out clears the message, while a refusal must leave the "session has ended" message on screen.
  - `Starting` is the initial screen, shown until `LoadClientId` and `RestoreSession` have answered. It offers nothing actionable. Without it, a relaunch while signed in would briefly show a sign-in step, which "Relaunch while signed in" forbids.
  - A restore that fails for a reason other than refused credentials (for example `Unreachable` at launch) goes through the same error-to-message mapping as sign-in failures and lands on `SignIn` with the Client ID pre-filled. Only refused credentials (`SessionEnded`) discard them, so the next launch retries the restore. The specs do not cover this case. It was decided during implementation.
- **`playback`**: state is the last reported playback, when it was received, any optimistic expectation, staleness, and a transient error message. Effects: `FetchPlayback`, `SendCommand(Command)`, and `SessionEnded`, which is addressed to `shell` rather than to the outside.

Time enters only through `Tick(now)` messages. Progress interpolation, the fetch cadence, back-off after a rate limit, and the 10-second error message timeout are computed from the instants carried by messages, so tests drive time by sending ticks. All of this is private implementation; tests cross only the interface.

`view_model` decides what is shown and which controls are enabled. `app` only renders it, so scenarios such as "controls are disabled" are tested in `core`.

*Alternative considered*: `update` calling the port directly. Rejected: `update` would become async, and tests would need a runtime and mocks with expectations instead of comparing returned values.

### 3. `shell` composes the domains and runs effects

`core::shell` is the only module that knows both domains.

- Its state holds a `session::State` and a `playback::State`. Its `update` routes each message to the domain it belongs to, and its view model is the session view model while signed out and the playback view model once signed in.
- Cross-domain facts pass through it: when `session` reaches `SignedIn`, `shell` starts `playback`; when `playback` returns `SessionEnded` (Spotify refused the credentials during a fetch or a command), `shell` sends the matching message to `session` and resets `playback`; on sign-out it resets `playback`.
- `shell::run_effect(effect, &ports) -> Option<Message>` is the one async function in `core`. It turns each effect into a call on the owning domain's port and each outcome into that domain's message. It is generic over the port traits and tested with in-memory fakes driven by a minimal executor, so `core` still depends on no runtime. `app` calls it inside `iced::Task`s.
- Playback's outcome messages carry the instant they arrived, which `core` cannot read. `run_effect` therefore receives a clock as a plain function. `app` passes `Instant::now` and tests pass a fake. This is a parameter, not a trait, so it adds no seam.
- `shell` drops playback results that arrive while signed out, and sign-in results that arrive when `session` is no longer waiting for the browser. Cancelling a sign-in aborts its task in `app`. `core` cannot abort a future.
- Before the first playback report, playback shows a `Loading` state with its controls disabled.

Ports, one per domain, in `core` types only:

- `session::Port`: load and save the Client ID, start sign-in, restore a Session, sign out. A sign-in is cancelled by dropping its future, not by a port call: `shell` turns `CancelSignIn` into `shell::Effect::AbortSignIn`, and `app` aborts the task that runs the sign-in, which frees the loopback port. The same `sign_out` call also carries out `DiscardCredentials`. Loading and saving the Client ID cannot fail from `core`'s point of view: an unreadable file counts as no Client ID.
- `playback::Port`: fetch playback state, send a command.

Each has two adapters, the real one in `encore-spotify` and a fake in `core`'s tests, so both are real seams. No other trait is introduced.

Errors cross the seam as one closed enum in `core::shared` (`AccessDenied`, `ClientRejected`, `AddressInUse`, `Unreachable`, `SessionEnded`, `PremiumRequired`, `DeviceUnavailable`, `RateLimited { retry_after }`, `Other`). Adapters map library errors into it; each domain maps the variants it can receive to the messages its specs require.

### 4. Playback model

`core::playback` models what Spotify reports as:

```
enum Playback {
    NoActiveDevice,
    NothingToShow { device: DeviceName },
    Track { device, title, artists, album, duration, position, is_playing, allowed: AllowedActions },
}
```

Episodes, ads and empty players collapse into `NothingToShow` in the adapter. `AllowedActions` comes from the restrictions Spotify reports with the playback state.

### 5. Polling and freshness

- `app` emits `Tick(now)` every 250 ms through an `iced` time subscription. `core` decides on each tick whether a `FetchPlayback` is due; `app` never decides.
- While visible, a fetch is due one second after the previous response arrived, and never while one is in flight. One second leaves margin under the 3-second requirement for a slow response.
- While hidden, no fetch is due. `WindowVisibilityChanged(true)` makes one due immediately.
- After `RateLimited { retry_after }`, the next fetch is due no earlier than `retry_after`, and the state is marked stale.
- After a failed fetch, the state is marked stale and the normal cadence continues.

*Alternative considered*: letting `app` own a one-second timer that directly triggers fetches. Rejected: cadence, back-off and visibility rules would sit in untested GUI code.

### 6. Optimistic commands

On a control press, `core` records an expectation (for example "paused"), applies it to the view model at once, and returns `SendCommand`. When the command result arrives it makes a fetch due immediately. The first playback state fetched after the command completes replaces the expectation, whatever it says. A failed command drops the expectation, sets the error message, and also makes a fetch due. Commands go out one at a time: a press while a command is unanswered updates the expectation at once but queues its command, sent when the previous one is answered, so Spotify cannot receive Play before an earlier Pause. A failed command also drops the commands queued behind it, since they were pressed against an expectation that did not hold.

Next and previous have no predictable result, so their expectation is only "position reset, awaiting new track"; the view keeps the old track until Spotify reports the new one.

### 7. Sign-in flow

- `encore-spotify::session` uses `rspotify`'s Authorization Code with PKCE client. Scopes: `user-read-playback-state` and `user-modify-playback-state`.
- The redirect URI is fixed: `http://127.0.0.1:8898/callback`. Spotify requires an exact match with a registered URI, so the port cannot be chosen at run time.
- Order of operations: bind `127.0.0.1:8898` first; if binding fails, report `AddressInUse` without opening the browser. Then open the authorization URL with the `open` crate, wait for exactly one request on `/callback`, check the `state` parameter, answer with a small "return to Encore" page, close the listener, and exchange the code.
- The listener is a hand-written single-request HTTP reader on a Tokio TCP listener. Parsing the request line into `code`, `state` or `error` is a pure function with its own tests.
- Cancelling drops the listener task, which frees the port.

*Alternative considered*: a custom URL scheme (`encore://callback`). Rejected: it needs per-platform registration with the desktop, which is packaging work that is out of scope.

*Alternative considered*: a web framework for the callback. Rejected: one request, once, does not justify the dependency.

### 8. Storage

- **Client ID**: a TOML file `config.toml` in the platform config directory given by the `directories` crate (`~/.config/encore/` on Linux, `~/Library/Application Support/` equivalent on macOS). It holds the Client ID and nothing secret.
- **Credentials**: only the refresh token is persisted, in the system keyring through the `keyring` crate, under service `encore`. Access tokens live in memory. `rspotify`'s own token cache file is disabled.
- The keyring backend is chosen to be pure Rust on Linux (Secret Service over `zbus`) so that no system development package is needed to build.
- If the keyring write fails, the adapter reports it as a non-fatal warning carried in the successful sign-in result; `core` turns it into the message required by the spec.
- Keyring operations run one at a time, in the order started, each in a task of its own so that dropping its caller cannot interrupt it. Each sign-in and restore starts a generation; signing out or abandoning a sign-in (cancel, failure) ends it. A refresh token of an ended generation is no longer written, and one it already wrote is removed. So a refresh still in flight on a cloned connection, or a cancelled sign-in caught mid-write, cannot bring the credentials back after the user signed out or cancelled.

### 9. Mapping Spotify responses

`encore-spotify::playback` converts `rspotify` models to `core::playback::Playback` in pure functions, tested with hand-built model values. HTTP status mapping: 401 after a failed refresh becomes `SessionEnded`; 403 with reason `PREMIUM_REQUIRED` becomes `PremiumRequired`; 404 with reason `NO_ACTIVE_DEVICE` becomes `DeviceUnavailable`; 429 becomes `RateLimited` with the `Retry-After` value; transport errors become `Unreachable`.

Settled during implementation:
- A 401 maps to `SessionEnded` whatever its body says. `rspotify` refreshes an expired token before the request and never retries after a 401.
- A refresh that the accounts service refuses comes back as a 400 `invalid_grant` from the token endpoint. It also maps to `SessionEnded`.
- When `Retry-After` is missing or cannot be read, the wait defaults to 5 seconds. An HTTP-date value is not parsed, because reading it would require the clock, and Spotify sends seconds.
- Found during manual verification: Spotify's current track object lacks fields that `rspotify` 0.16.1 still requires, such as `external_ids`, so `rspotify` returns the track as `PlayableItem::Unknown` and it showed as "Nothing to show". The adapter now reads an `Unknown` item again, using only the fields Encore shows (type, name, artists, album name, duration). Anything that is not a track still shows as "Nothing to show". This is the "`rspotify` lags behind" risk.
- Mapping the models needs `chrono`, because `rspotify` does not re-export it. Reading the error body needs `serde_json`.

### 10. Testing

- Every spec scenario maps to at least one `core` test, named after the scenario, written through the interface of the owning domain (or of `shell` when two domains are involved) and asserting on the view model and the returned effects.
- An architecture test at workspace level fails when a file under one domain's directory imports another domain, in any crate, or when `encore-core`'s dependency tree contains a GUI, runtime or network crate. It is the automated guard for `docs/domains.md`.
- `encore-spotify` tests cover the pure parts (model mapping, error mapping, callback parsing, config file round-trip in a temporary directory) and the loopback listener against a local TCP client. Nothing contacts Spotify. The system keyring is not exercised by automated tests; the ordering of keyring operations is, against an in-memory keyring.
- `encore-app` has no automated tests in this change: it renders the view model and forwards messages. It is verified by the manual checklist in the last task group, with a real account.

## Risks / Trade-offs

- [`rspotify` 0.16 may lag behind recent Web API changes or pull in native TLS] → It sits behind `session::Port` and `playback::Port`; the first `spotify` task checks that it builds with `rustls` and that the two endpoints used still exist. Fallback is a small `reqwest` client behind the same ports.
- [Polling once per second may hit Spotify's rate limit] → The 429 path is specified and tested from the start; the interval is one constant in `core`.
- [Wayland may not report that the window is hidden] → Visibility only reduces traffic. If no event arrives the app keeps polling, which still satisfies the freshness requirement.
- [A fixed port can be taken by another program] → Specified behaviour: clear message, browser not opened. Making the port configurable is left for the settings change.
- [The keyring may be locked or absent, for example a session without KWallet] → Specified behaviour: signed in for the current run, with a warning.
- [Optimistic state can briefly disagree with reality] → The first fetch after the command always wins.
- [macOS is not verified] → No platform-specific code is written; crates are chosen for having macOS backends. Verification is a later change.
- [`iced` API details (window events, task and subscription names) differ between versions] → Pinned to 0.14; all such code is confined to `encore-app`.
- [GPU rendering] → Found during manual verification: with `iced`'s wgpu renderer, the window showed visual artefacts on an NVIDIA GPU under KDE Wayland. They disappeared with the tiny-skia software renderer. `encore-app` is therefore built with tiny-skia only, which is enough for an interface of text, buttons and a progress bar. Reconsider when Encore shows artwork or animations.

## Open Questions

- Does Spotify's rate limit tolerate one request per second over long sessions? Observed during manual verification; only the interval constant would change.
- Known gap, accepted for this change: a fetch or command result from a previous Session can still be in flight after a quick sign-out and sign-in, and it would be applied to the new Session. Closing that gap would mean tagging effects with a Session generation. The window is a fraction of a second, so it is left for `harden-error-handling`.
- Which `iced` window events are delivered on KDE Wayland when the window is minimised or on another virtual desktop? Affects only how often the app polls while hidden.
  - Partial answer, from the iced 0.14 and winit source and not yet observed at run time: iced has no visibility, occlusion or minimise event. winit emits `Occluded` only on X11, and iced does not forward it. `window::is_minimized` always returns `None` on Wayland. Focus events exist, but an unfocused window can still be visible, so treating focus loss as hidden would break the 3-second freshness requirement. On Wayland the app therefore never reports the window as hidden and keeps polling, which is the fallback accepted under Risks. `WindowVisibilityChanged` stays in `core`, and `app` sends it only where the platform delivers a real signal.
