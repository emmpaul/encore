# Tasks

Every behaviour is a pair of tasks. The **red** task writes the tests and is complete only when `cargo test` has been run and the new tests fail for the expected reason (missing behaviour, not a typo or a compile error elsewhere). The **green** task writes the production code and is complete when those tests pass and nothing else broke. No production code is written in a red task.

Module paths follow `docs/domains.md`. Tests of a domain go through its interface only (`update`, `view_model`, returned effects).

## 1. Workspace scaffolding

- [x] 1.1 Create the root `Cargo.toml` workspace (members `crates/*`, `exclude = ["spikes"]`, shared package metadata, licence `MIT OR Apache-2.0`) and `rust-toolchain.toml` pinning stable; verify `cargo metadata` succeeds
- [x] 1.2 Create crates `encore-core` (lib), `encore-spotify` (lib), `encore-app` (binary `encore`) with dependencies pointing inward only, and the empty domain modules `session` and `playback` in each, plus `shared` and `shell` in `encore-core`; verify `cargo build --workspace` succeeds and `cargo tree -p encore-core` lists neither `iced`, `tokio` nor `rspotify`
- [x] 1.3 Red: write the workspace architecture test (`tests/architecture`): no file under a domain directory imports another domain, in any crate; `encore-core`'s dependency tree holds no GUI, runtime or network crate; verify it fails against a deliberately planted cross-domain import, then remove the plant
- [x] 1.4 Green: make the architecture test pass on the scaffold and part of `cargo test --workspace`; verify it passes, and fails again if the plant from 1.3 is restored
- [x] 1.5 Add a short `README.md` (what Encore is, how to create the Spotify app and register `http://127.0.0.1:8898/callback`, how to build and run, pointers to `GLOSSARY.md` and `docs/domains.md`); verify the README's build command runs as written
- [x] 1.6 Add workspace lints (`clippy::all` as warnings, `unsafe_code` forbidden) and verify `cargo clippy --workspace -- -D warnings` and `cargo fmt --check` pass

## 2. Domain `session` in `core` (capability `authentication`)

- [x] 2.1 Red: tests in `core::session` for "Client ID is supplied by the user" (first launch, Client ID entered, surrounding whitespace ignored, blank Client ID) asserting on the view model; verify they fail
- [x] 2.2 Green: `session::{State, Message, Effect, update, view_model}` for the first-run screen, with private fields; verify the 2.1 tests pass
- [x] 2.3 Red: tests for "Client ID is remembered" and "Sign-in through the system browser" (stored Client ID pre-filled, successful sign-in, waiting for the browser, cancel) asserting on screens and returned effects (`SaveClientId`, `StartSignIn`, `CancelSignIn`); verify they fail
- [x] 2.4 Green: sign-in screen, waiting state and transitions; verify the 2.3 tests pass
- [x] 2.5 Red: tests for "Sign-in failures are reported", one per error variant (`AccessDenied`, `ClientRejected`, `AddressInUse`, `Unreachable`), asserting the screen, the kept Client ID and the message; verify they fail
- [x] 2.6 Green: the error enum in `core::shared` and `session`'s mapping of it to user messages; verify the 2.5 tests pass
- [x] 2.7 Red: tests for "Session survives restarts", the keyring-unavailable warning, and "Sign-out" (relaunch while signed in, credentials refused, sign out keeps the Client ID); verify they fail
- [x] 2.8 Green: startup sequence (`LoadClientId`, `RestoreSession`), the session-ended message, sign-out (`SignOut`); verify the 2.7 tests pass and `cargo test -p encore-core` is green

## 3. Domain `playback` in `core` (capability `now-playing`)

- [x] 3.1 Red: tests in `core::playback` for "Current track is shown", "No active device is an explicit state" and "Content that is not a track", feeding a fetched `Playback` of each variant and asserting the view model; verify they fail
- [x] 3.2 Green: the `Playback` model and `playback::{State, Message, Effect, update, view_model}`; verify the 3.1 tests pass
- [x] 3.3 Red: tests for "Playback progress is shown" driven by `Tick(now)` (advances while playing, holds while paused, corrected by a new report, capped at the duration); verify they fail
- [x] 3.4 Green: progress interpolation from the instant of the last report, private to the module; verify the 3.3 tests pass
- [x] 3.5 Red: tests for "Playback state stays fresh": `FetchPlayback` is returned one second after the previous response, never while a fetch is in flight, never while hidden, and immediately when the window becomes visible; verify they fail
- [x] 3.6 Green: the fetch scheduler inside `update`; verify the 3.5 tests pass
- [x] 3.7 Red: tests for "Stale information is marked" (failed fetch keeps the last state and marks it, success clears the mark, `RateLimited { retry_after }` delays the next fetch at least that long); verify they fail
- [x] 3.8 Green: staleness flag and rate-limit back-off; verify the 3.7 tests pass and `cargo test -p encore-core` is green

## 4. Domain `playback` in `core` (capability `playback-control`)

- [x] 4.1 Red: tests in `core::playback` for "Play and pause" and "Next and previous" asserting the returned `SendCommand` and the action the play/pause control presents; verify they fail
- [x] 4.2 Green: command messages and effects; verify the 4.1 tests pass
- [x] 4.3 Red: tests for "Controls are disabled without a playable target" and "Controls follow what Spotify allows" asserting the enabled flags in the view model; verify they fail
- [x] 4.4 Green: control availability from `Playback` and its allowed actions; verify the 4.3 tests pass
- [x] 4.5 Red: tests for "Commands give immediate feedback" (expectation applied in the same `update` call, fetch due as soon as the command finishes, the next report always replaces the expectation); verify they fail
- [x] 4.6 Green: optimistic expectation handling; verify the 4.5 tests pass
- [x] 4.7 Red: tests for "Command failures are reported" (`PremiumRequired`, `DeviceUnavailable`, `Unreachable` messages; message cleared by a later success or after 10 seconds of ticks; a `SessionEnded` failure returns the `SessionEnded` effect); verify they fail
- [x] 4.8 Green: command error messages and their expiry; verify the 4.7 tests pass and `cargo test -p encore-core` is green

## 5. `shell` in `core`: composition, ports and effect runner

- [x] 5.1 Red: tests in `core::shell` for composition (the session view model is shown while signed out and the playback one once signed in; reaching `SignedIn` starts playback fetching; a `SessionEnded` effect from `playback` returns the user to the sign-in screen with the session-ended message and resets playback; sign-out resets playback); verify they fail
- [x] 5.2 Green: `shell::{State, Message, Effect, update, view_model}` routing to the two domains; verify the 5.1 tests pass and the architecture test still passes
- [x] 5.3 Red: declare `session::Port` and `playback::Port` as signatures only, write in-memory fakes in the test module, and write tests that `shell::run_effect` turns each effect into the right port call and each outcome into the right message; verify they fail
- [x] 5.4 Green: implement `shell::run_effect`; verify the 5.3 tests pass
- [x] 5.5 Red: journey tests that loop `shell::update` and `shell::run_effect` against the fakes (first launch to now-playing; relaunch with a stored Session; pause then failure for lack of Premium); verify they fail or, if they already pass, that each fails when its key assertion is inverted
- [x] 5.6 Green: fix whatever the journeys reveal; verify `cargo test -p encore-core` is green and `cargo tree -p encore-core` still shows no runtime, GUI or network crate

## 6. Adapters in `spotify`

- [x] 6.1 Add `rspotify` (PKCE, `rustls`, no token cache file), `keyring` (pure-Rust Secret Service backend on Linux), `directories`, `open`, `toml`, `tokio`; verify `cargo build -p encore-spotify` succeeds with no system development package installed, and record in `design.md` any deviation (including falling back to a `reqwest` client)
- [x] 6.2 Red: tests in `spotify::session` for parsing the callback request line into code and state, an `error` parameter, a mismatched state, and an unrelated path; verify they fail
- [x] 6.3 Green: the pure callback parser; verify the 6.2 tests pass
- [x] 6.4 Red: tests in `spotify::session` for the loopback listener using a local TCP client (delivers the parsed callback, answers with the "return to Encore" page, reports `AddressInUse` when the port is taken, frees the port when cancelled); verify they fail
- [x] 6.5 Green: the single-request listener on `127.0.0.1:8898`; verify the 6.4 tests pass
- [x] 6.6 Red: tests in `spotify::session` for the Client ID file round-trip in a temporary directory (missing file, save then load, file contains no token); verify they fail
- [x] 6.7 Green: the TOML-backed Client ID storage; verify the 6.6 tests pass
- [x] 6.8 Red: tests in `spotify::playback` for mapping `rspotify` playback models to `core::playback::Playback` (track, several artists, paused, episode, nothing loaded, no active device, disallowed actions); verify they fail
- [x] 6.9 Green: the model mapping; verify the 6.8 tests pass
- [x] 6.10 Red: tests for mapping API failures to the shared error enum (401 after refresh, 403 `PREMIUM_REQUIRED`, 404 `NO_ACTIVE_DEVICE`, 429 with `Retry-After`, transport error); verify they fail
- [x] 6.11 Green: the error mapping; verify the 6.10 tests pass
- [x] 6.12 Implement `session::Port` and `playback::Port` on top of the tested pieces (PKCE flow, browser launch, refresh token in the keyring, silent refresh, the two scopes), with no decision about what the user sees; verify `cargo test --workspace` is green including the architecture test, that no test opens a connection to a Spotify host, and that `cargo clippy --workspace -- -D warnings` passes

## 7. Views in `app`

- [x] 7.1 Add `iced` 0.14 and open an empty window titled "Encore"; verify `cargo run -p encore-app` shows the window on KDE Wayland and that the build needs no system development package
- [x] 7.2 Wire the loop: `iced` messages into `core::shell::update`, returned effects into `iced::Task`s that call `shell::run_effect` with the real adapters, a 250 ms `Tick` subscription, and window visibility events where the platform delivers them; verify by logging that a `Tick` reaches `core` and a `RestoreSession` effect runs at startup
- [x] 7.3 In `app::session`, render the first-run, sign-in and waiting screens from the session view model (Client ID field, redirect URI text that can be selected and copied, sign-in, cancel, error message); verify by hand each "Client ID is supplied by the user" scenario
- [x] 7.4 In `app::playback`, render the now-playing screen from the playback view model (track, artists, album, device name, elapsed and total time, progress bar, stale indicator, "No active device", "Nothing to show", play/pause, next, previous, transient error, sign out); verify by hand that disabled controls cannot be activated, and by reading the code that no view computes a condition the view model already provides

## 8. Integration verification

- [ ] 8.1 With a real Premium account and a personal Client ID, walk every scenario of the three specs that can be produced by hand (including denying access, starting sign-in with port 8898 occupied, relaunching while signed in, playing and skipping from a phone, closing every Device, disconnecting the network) and record pass or fail for each in `verification.md` inside this change; verify no scenario is left unrecorded
- [x] 8.2 Check that credentials are in the keyring and not on disk: verify `grep -ri` for the refresh token under the config directory finds nothing and that the keyring shows an `encore` entry
- [ ] 8.3 Leave the app visible for 30 minutes during playback and verify no rate-limit response appears in the logs; if one does, adjust the polling interval constant and its tests, and note the result under Open Questions in `design.md`
- [x] 8.4 Run `cargo test --workspace`, `cargo clippy --workspace -- -D warnings` and `cargo fmt --check`; verify all pass
- [x] 8.5 Review the code against the eight rules of `docs/domains.md`, in particular rules 5 and 6 which no test covers, and record the result in `verification.md`; add to `GLOSSARY.md` any domain term introduced during the work and list what remains unverified on macOS; verify the record names each rule

## Workflow follow-up

- Archive the change once the verification record is complete, and close its GitHub issue.
- Pick the next issue from the milestones: `add-device-selection` or, if the librespot spike has succeeded, decide whether `add-local-playback` moves ahead of it.
