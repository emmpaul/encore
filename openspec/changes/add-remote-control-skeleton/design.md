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

This change touches two domains, `session` (capability `authentication`) and `playback` (capabilities `now-playing` and `playback-control`), plus `shared` and `shell`. It respects every rule of `docs/domains.md` and bends none.

*Alternative considered*: a single crate with modules. Rejected because a crate boundary is the only thing the compiler enforces between layers.

*Alternative considered*: one crate per domain. Rejected: with two domains it multiplies manifests for no gain, and domains do not vary independently of the layer they sit in.

### 2. Each domain in `core` is a pure state machine behind one small interface

`core::session` and `core::playback` each expose exactly the interface defined in `docs/domains.md`: `State`, `Message`, `Effect`, `update`, `view_model`, and one port trait.

```
fn update(state: &mut State, message: Message) -> Vec<Effect>
```

- **`session`**: state is the current screen (`FirstRun`, `SignIn`, `WaitingForBrowser`, `SignedIn`) with the Client ID and any message to show. Effects: `LoadClientId`, `SaveClientId`, `RestoreSession`, `StartSignIn`, `CancelSignIn`, `SignOut`.
- **`playback`**: state is the last reported playback, when it was received, any optimistic expectation, staleness, and a transient error message. Effects: `FetchPlayback`, `SendCommand(Command)`, and `SessionEnded`, which is addressed to `shell` rather than to the outside.

Time enters only through `Tick(now)` messages. Progress interpolation, the fetch cadence, back-off after a rate limit, and the 10-second error message timeout are computed from the instants carried by messages, so tests drive time by sending ticks. All of this is private implementation; tests cross only the interface.

`view_model` decides what is shown and which controls are enabled. `app` only renders it, so scenarios such as "controls are disabled" are tested in `core`.

*Alternative considered*: `update` calling the port directly. Rejected: `update` would become async, and tests would need a runtime and mocks with expectations instead of comparing returned values.

### 3. `shell` composes the domains and runs effects

`core::shell` is the only module that knows both domains.

- Its state holds a `session::State` and a `playback::State`. Its `update` routes each message to the domain it belongs to, and its view model is the session view model while signed out and the playback view model once signed in.
- Cross-domain facts pass through it: when `session` reaches `SignedIn`, `shell` starts `playback`; when `playback` returns `SessionEnded` (Spotify refused the credentials during a fetch or a command), `shell` sends the matching message to `session` and resets `playback`; on sign-out it resets `playback`.
- `shell::run_effect(effect, &ports) -> Option<Message>` is the one async function in `core`. It turns each effect into a call on the owning domain's port and each outcome into that domain's message. It is generic over the port traits and tested with in-memory fakes driven by a minimal executor, so `core` still depends on no runtime. `app` calls it inside `iced::Task`s.

Ports, one per domain, in `core` types only:

- `session::Port`: load and save the Client ID, start and cancel sign-in, restore a Session, sign out.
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

On a control press, `core` records an expectation (for example "paused"), applies it to the view model at once, and returns `SendCommand`. When the command result arrives it makes a fetch due immediately. The first playback state fetched after the command completes replaces the expectation, whatever it says. A failed command drops the expectation, sets the error message, and also makes a fetch due.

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

### 9. Mapping Spotify responses

`encore-spotify::playback` converts `rspotify` models to `core::playback::Playback` in pure functions, tested with hand-built model values. HTTP status mapping: 401 after a failed refresh becomes `SessionEnded`; 403 with reason `PREMIUM_REQUIRED` becomes `PremiumRequired`; 404 with reason `NO_ACTIVE_DEVICE` becomes `DeviceUnavailable`; 429 becomes `RateLimited` with the `Retry-After` value; transport errors become `Unreachable`.

### 10. Testing

- Every spec scenario maps to at least one `core` test, named after the scenario, written through the interface of the owning domain (or of `shell` when two domains are involved) and asserting on the view model and the returned effects.
- An architecture test at workspace level fails when a file under one domain's directory imports another domain, in any crate, or when `encore-core`'s dependency tree contains a GUI, runtime or network crate. It is the automated guard for `docs/domains.md`.
- `encore-spotify` tests cover the pure parts (model mapping, error mapping, callback parsing, config file round-trip in a temporary directory) and the loopback listener against a local TCP client. Nothing contacts Spotify. The keyring is not exercised by automated tests.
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

## Open Questions

- Does Spotify's rate limit tolerate one request per second over long sessions? Observed during manual verification; only the interval constant would change.
- Which `iced` window events are delivered on KDE Wayland when the window is minimised or on another virtual desktop? Affects only how often the app polls while hidden.
