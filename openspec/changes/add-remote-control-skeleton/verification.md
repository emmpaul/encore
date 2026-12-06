# Verification

## Scenarios

Walked by hand on 2026-12-06, on Linux (KDE Plasma, Wayland), with a real Premium account and a personal Client ID. Unless noted otherwise, the Active Device was a MacBook running the Spotify desktop app.

| Spec | Scenario | Result | Notes |
| --- | --- | --- | --- |
| authentication | Successful sign-in | pass | |
| now-playing | Nothing is active | pass | "No active device" shown before anything played |
| now-playing | Track playing | pass after fix | It first showed "Nothing to show": `rspotify` could not parse Spotify's current track object. Fixed in the adapter, red then green (design.md, decision 9). |
| now-playing | A device becomes active | pass | |
| authentication | Relaunch while signed in | pass | after relaunching to pick up the fix |
| now-playing | Progress advances while playing | pass | |
| now-playing | Progress holds while paused | pass | |
| playback-control | Pause | pass | |
| playback-control | Pause is reflected at once | pass | |
| playback-control | Control shows the available action | pass | |
| playback-control | Resume | pass | |
| playback-control | Next | pass | |
| playback-control | Skip is confirmed | pass | |
| playback-control | Previous | pass | |
| now-playing | Track changed on another device | pass | |
| now-playing | Track paused | pass | paused from the MacBook |
| now-playing | Several artists | pass | |
| now-playing | Podcast episode playing | pass | |
| playback-control | Nothing to show (controls disabled) | pass | |
| playback-control | No active device (controls disabled) | pass | |
| now-playing | Connection lost | pass | network disconnected while a track was shown |
| playback-control | Network unreachable (command) | pass | |
| now-playing | Connection restored | pass | |
| authentication | Sign out | pass | keyring contents checked separately in 8.2 |
| authentication | Relaunch after sign-out | pass | |
| authentication | Redirect address unavailable | pass | port 8898 held by `python3 -m http.server`; the browser was not opened |
| authentication | Successful sign-in (again) | pass | after the port was freed |
| authentication | First launch | pass | |
| authentication | Client ID entered | pass | |
| authentication | Blank Client ID | pass | |
| authentication | Surrounding whitespace is ignored | pass | also checked on the real binary under Xvfb: `config.toml` holds the trimmed ID |
| authentication | Client ID remembered (relaunch after a Client ID was stored) | pass | |
| authentication | Waiting for the browser | pass | |
| authentication | User cancels while waiting | pass | |
| authentication | Access denied in the browser | pass | |
| authentication | Client ID rejected | pass | with a made-up Client ID |
| playback-control | Active device disappeared | pass | Spotify quit on the MacBook, then Pause |
| authentication | Stored credentials no longer accepted | pass | access removed at spotify.com/account/apps, then relaunch |
| playback-control | Device becomes active (controls enabled) | pass | |
| authentication | Account without Premium | not producible by hand | the account is Premium; covered by `core` and adapter tests |
| playback-control | Skipping not allowed | not producible by hand | covered by `core` and adapter tests |
| authentication | Keyring unavailable | not producible by hand | covered by `core` tests and `sign_in_outcome` |
| now-playing | Window shown again | holds trivially | Wayland reports no visibility, so Encore never considers itself hidden and keeps polling |
| now-playing | Spotify asks the application to slow down | see 8.3 | |
| authentication | Access expires during use | see 8.3 | an access token lasts one hour |
| authentication | Credentials after sign-in | pass | see "Credentials (8.2)" below |
| — | Rendering | pass after fix | With the default wgpu renderer (NVIDIA GPU, KDE Wayland), the window showed visual artefacts. They disappeared with `ICED_BACKEND=tiny-skia`. The user chose software rendering only, so `encore-app` no longer enables wgpu. Re-checked: no artefacts with the default build. |

### Credentials (8.2)

Checked after signing in again, without reading any secret:

- `~/.config/encore/` holds a single file, `config.toml`, with a single key, `client_id`. A case-insensitive `grep` for `token`, `refresh` and `access` under that directory finds nothing.
- The Secret Service holds exactly one item with the attribute `service=encore`, in the KDE Wallet collection (`busctl --user … SearchItems a{ss} 1 service encore` returns one unlocked item). Only object paths were queried.
- The stderr trace (`ENCORE_LOG=1`) prints messages and effects only. Client IDs are redacted, and no token ever passes through `core`'s messages.

Note to check during 8.1:

- **Client ID rejected.** This is unverified and comes from memory of Spotify's behaviour. For an invalid Client ID, or a redirect URI that is not registered, Spotify may show an error page on its own site instead of redirecting back to `127.0.0.1:8898`. Encore would then stay on "Waiting for the browser", where the user can still cancel. The "check the Client ID and the registered redirect URI" message would only appear when the code exchange fails (`spotify/src/session/sign_in.rs:44-52`). Record what Spotify actually does for each of the two causes.

## Rules review

This is a review of the whole workspace against the eight rules of `docs/domains.md`, as amended by this change for rule 2. It was done after tasks 6.12 and 7.2 to 7.4.

The automated guards were run first, from the workspace root:

- `cargo test -p encore-architecture`: 13 + 2 passed.
- `cargo tree -p encore-core -e normal,build`: `encore-core` alone, with no dependency.

Rules 5 and 6 have no test, so they were reviewed by reading every non-test line of `crates/spotify/src` and `crates/app/src`. The reviewer wrote `core::session` and `core::shell`, so `shell` was re-read against rule 3 too.

A **finding** is something worth a decision that does not break the rule as written. A **violation** breaks it.

### 1. A domain never reaches into another domain

**Verdict: holds.**

- The architecture test passes (`tests/architecture/tests/rules.rs`).
- In `core`, `session/mod.rs:3` and `playback/mod.rs:8` import only `crate::shared`. Only `shell/mod.rs:8-9` imports both domains.
- Across the three crates, `grep -rnE "use .*(playback|session)" crates/*/src/session crates/*/src/playback` finds no cross-domain import. Its only hit, `pause_playback` in `spotify/src/playback/remote.rs:29`, is a method name.
- In `app`, only the composition code sees both domains: `main.rs:10` and `effects.rs:6`. The views `app/src/session/mod.rs:7` and `app/src/playback/mod.rs:6` each import their own domain only.

### 2. What two domains both need lives in `shared/`

**Verdict: holds.**

- `core/src/shared/mod.rs` holds one type, `Error`, with no `impl` and no function.
- `spotify/src/shared/` holds what the amended rule allows:
  - `client.rs`: construction of the `rspotify` client;
  - `connection.rs`: the authenticated connection, with token refresh;
  - `credentials.rs`: the keyring store;
  - `failure.rs`: extraction and translation of library errors into `Error`;
  - `stub.rs`: test-only (`#[cfg(test)]`, `shared/mod.rs:9`).
- None of it decides what the user sees. The only texts in that directory are in comments and tests.

**Findings:**

- **The redirect URI is defined in three places.** `core/src/session/mod.rs:6` holds the one shown to the user. `spotify/src/shared/mod.rs:20` holds the one used to restore. `spotify/src/session/listener.rs:19-20` holds the bound address. Each is pinned by its own crate's tests, but nothing checks they agree. A test in `spotify` comparing its constants with what `core`'s session view model shows would close this; it needs no new dependency, since `spotify` already depends on `core`.
  - *Resolved.* `spotify::shared::tests::the_redirect_uri_is_the_one_the_user_is_told_to_register` checks that `REDIRECT_URI` equals the URI in `core`'s session view model, and `session::sign_in::tests::flow::the_redirect_uri_is_the_one_registered_with_spotify` ties it to the listener's address. With a port of 8899 planted in `spotify`, both failed. The plant was then removed.
- **`Connection::restore` (`spotify/src/shared/connection.rs:42`) is used by the session adapter only.** It stays in `shared` because it builds the shared connection, which the amended rule allows. It is noted so that later changes do not take it as precedent for putting session behaviour in `shared`.

### 3. Domains talk through `shell`

**Verdict: holds.**

- `playback` tells about a Session it can no longer use only by returning `playback::Effect::SessionEnded` (`core/src/playback/mod.rs:389` and `:409`).
- `shell` passes it on to `session` as `session::Message::SessionEnded` (`core/src/shell/mod.rs`, `route_playback`). It also starts `playback` when `session` reaches `SignedIn` and resets it when `session` leaves `SignedIn` (`update_session`).
- `session` never mentions `playback`, and the other way round.
- In `spotify`, the two adapters share one `Slot` (`spotify/src/lib.rs:14-20`, `shared/connection.rs:20`). The session adapter fills it, and the playback adapter reads it. This is the authenticated connection that the amended rule 2 places in `shared/`; it is not a domain-to-domain message.

**Finding on the reviewer's own code:**

- **A session guard sat in `shell`.** `shell::update_session` dropped `SignInSucceeded` and `SignInFailed` unless `session` was `WaitingForBrowser`. This is a session concern: only `session` needs its own screen to decide it. `session` already guards `SignInPressed` and `CancelPressed` itself. This did not break rule 3; it was a matter of where the depth sits.
- **Resolved.** The guard was moved into `session::update`:
  - Red: `session::tests::sign_in_results_out_of_turn_are_ignored` has 4 tests: after a cancel, while signed in, while starting, and on the first-run screen. Each checks both results. All 4 failed on the unchanged-view-model assertion.
  - Green: the guard was written at the top of `session::update`, and 140 tests passed in `encore-core`.
  - The guard was then removed from `shell`. `shell::tests::messages_out_of_turn::a_sign_in_result_arriving_when_not_waiting_for_the_browser_is_dropped` still passes and now acts as a check through `shell`.
  - `cargo test --workspace` then passed: core 140, spotify 112, app 8, architecture 13 + 2. `cargo clippy --workspace -- -D warnings` is clean.

### 4. `core` stays pure

**Verdict: holds.**

- `crates/core/Cargo.toml` has an empty `[dependencies]` and no dev-dependencies. `cargo tree -p encore-core -e normal,build` lists `encore-core` alone.
- In the non-test sources of `crates/core/src`, `grep -rnE "std::(fs|net|process|env|thread)|Instant::now|SystemTime|tokio|iced|rspotify|println|eprintln"` has one hit: the doc comment at `shell/mod.rs:142`, which says that `app` passes `Instant::now`.
- `run_effect` takes the clock as a parameter.
- The test modules read `Instant::now()` (90 times) only to get an arbitrary base instant. Time still reaches the code under test through messages.

### 5. `spotify` holds no decisions

**Verdict: holds, with five findings below.**

Every `if` and `match` in `crates/spotify/src` (non-test) was read. Most of them translate: library types become `core` types, and failures become `Error`. Those are:

- `failure.rs:90-133`: statuses and reasons to `Error`, as in design decision 9;
- `sign_in.rs:44-62`: a code-exchange failure and an `error` callback parameter to `Error`;
- `listener.rs:36-41`: a bind failure to `AddressInUse` or `Other`;
- `config.rs:45-53`: a missing file to `None`;
- `credentials.rs:16-41`: keyring results;
- `model.rs:11-48`: `rspotify` playback to `Playback`, with episodes, ads and an empty player collapsed into `NothingToShow`, as design decision 4 prescribes;
- `connection.rs:66-93`: a missing or refused refresh to `SessionEnded`.

The return page in `listener.rs:25` is the only user-visible text in the crate. Design decision 7 prescribes it, and it is the same for every callback, so no condition chooses it.

**Findings.** None breaks the rule as written. The closed `Error` enum and the infallible ports leave the adapter no other way to express these cases, but each one does choose what the user ends up seeing. Each was decided as recorded below.

1. **A locked or absent keyring at launch is shown as "signed out".**
   - Location: `session/adapter.rs:73-75`, `let Ok(Some(refresh_token)) = load_refresh_token().await else { return Ok(false) };`.
   - `KeyringUnavailable` becomes "no Session stored". The user lands on the sign-in screen with no message, and `core` never learns why.
   - Proposed fix: return `Err(Error::Other)` for `Err(KeyringUnavailable)`. `core` would then show its restore-failure message, and the choice would be made in `core`. A precise message would need a new `Error` variant and spec text.
   - *Decision: kept as is.* The spec requires a keyring warning only at sign-in ("Keyring unavailable"). At launch, a generic restore-failure message would mislead more than a plain sign-in screen.
2. **A sign-in without a refresh token is reported as a keyring failure.**
   - Location: `session/adapter.rs:96-99`. A sign-in where Spotify returned no refresh token gives `KeyringUnavailable`, so the keyring warning is shown.
   - What the warning says will happen (sign in again at the next launch) is true, but the cause it names is wrong. This is low impact, since PKCE always returns a refresh token.
   - No fix proposed unless the lead wants an exact cause.
   - *Decision: kept as is*, given the low impact.
3. **A failed keyring delete at sign-out is only logged.**
   - Location: `session/adapter.rs:104-109`.
   - If the delete fails, the user sees the sign-in screen, but the next launch restores the Session silently. That contradicts the "Sign out" scenario ("the system keyring no longer holds the credentials").
   - The cause is the port contract, `sign_out` with no result, which the reviewer proposed in group 5. The adapter has nowhere to report the failure.
   - Proposed fix: `sign_out` returns `Result<(), Error>`. `session` then shows a message on failure, which needs spec text for that case.
   - *Decision: known gap, out of scope for this change.* See "Known gaps".
4. **A failed write of a rotated refresh token is only logged.**
   - Location: `session/adapter.rs:120-131` (`persist_rotated`).
   - The next launch's restore is then refused, and the user sees "Your session has ended" with no warning at the time. This shares the cause of finding 3.
   - Proposed fix: none in this change. It is recorded here so that manual verification (8.2) watches for it.
   - *Decision: recorded, and checked in 8.2.* See "Known gaps".
5. **The default back-off after a 429 without `Retry-After` is chosen in `spotify`.**
   - Location: `failure.rs:13-14` and `:127-133`. A 429 without a usable `Retry-After` becomes `RateLimited { retry_after: 5 s }`.
   - Back-off policy is `core`'s concern (design decision 5).
   - Proposed fix: let `core` choose the default. That means either changing `RateLimited` to carry `Option<Duration>`, or keeping the shape and documenting the 5 s as a translation default. The first changes the agreed shape of the shared enum.
   - *Decision: kept, as a documented policy.* `design.md`, decision 9, "Settled during implementation", records the 5-second default and why an HTTP-date `Retry-After` is not parsed: reading it would need the clock, and Spotify sends seconds.

Two more points were noted but are not decisions about what the user sees. Both are accepted:

- **A forged callback ends the sign-in.** `sign_in.rs:60` turns `StateMismatch` into `Error::Other`. Any local process that sends a request with a wrong `state` to `127.0.0.1:8898/callback` ends a pending sign-in with "Sign-in failed. Try again." Ignoring mismatched requests and waiting on would be stricter.
  - *Accepted* because it is safe: the `state` check comes first, so a forged request never gets a code accepted or an error reported as Spotify's. The worst outcome is a failed sign-in that the user can start again. Only a process on the same machine can send it, and such a process could disturb a sign-in in other ways too.
- **No connection becomes `SessionEnded`.** `playback/adapter.rs:25-27` turns an empty `Slot` into `Error::SessionEnded`. During a sign-out, the `Slot` is emptied (`session/adapter.rs:105`) before `SignedOut` reaches `core`. A fetch in that window can therefore show "Your session has ended" for a moment and emit a redundant `DiscardCredentials`, until `SignedOut` clears the message.
  - *Accepted* because the final state is correct: signed out, Client ID kept, no message. The redundant `DiscardCredentials` repeats a keyring delete that succeeds when there is nothing to delete (`shared/credentials.rs:35-41`). The window lasts only as long as the keyring delete takes, and the only visible effect is a brief, true-in-substance message.

### 6. `app` holds no decisions either

**Verdict: holds after fix.** The violation below was found in review and then fixed.

Every condition in `crates/app/src` (non-test) was read:

- `main.rs:70-75`: chooses the screen from the `shell::ViewModel` variant.
- `session/mod.rs:13-37`: one branch per `Screen`.
- `session/mod.rs:31, 44`: enabled actions from `cancel_enabled` and `sign_in_enabled`.
- `session/mod.rs:61-64`: shows the message if there is one.
- `playback/mod.rs:19-26`: one branch per `Content`.
- `playback/mod.rs:28-31`: a label per `PlayPauseAction`.
- `playback/mod.rs:33-47`: enabled controls from `controls.*_enabled`.
- `playback/mod.rs:91-95`: optional texts.
- `effects.rs:38-51`: runs `StartSignIn` abortably and aborts it on `AbortSignIn`, as `shell::Effect` documents.
- `trace.rs`: redaction and sampling of a stderr trace, never shown in the window.

All of these render the view model or wire effects.

**Violation:**

- Location: `app/src/playback/mod.rs:68-73`.
  ```rust
  let progress = if duration > 0.0 { track.elapsed.as_secs_f32() / duration } else { 0.0 };
  ```
- The view computes the progress fraction and decides what a zero-length track shows. The view model provides `elapsed` and `duration`, but it should provide the fraction itself.
- *Fixed, red then green.* `core::playback::TrackView` now has `progress: f32` (0.0 to 1.0), computed in `view_model`: it is 0.0 for a zero duration and clamped otherwise. Three tests in `playback::tests::playback_progress_is_shown` cover it: the elapsed share, a zero duration and the end of the track. The view renders `progress_bar(0.0..=1.0, track.progress)` (`app/src/playback/mod.rs:73`) with no arithmetic.
- `TrackView` implements `Eq` by hand, because `progress` is an `f32` and `shell::ViewModel` derives `Eq`. This is sound because the value is never NaN.

**Findings:**

- **The sign-out button is always enabled.** `playback/mod.rs:57`, `button(text("Sign out")).on_press(Action::SignOut)`, always enables it. No `sign_out_enabled` flag exists; the lead accepted that in group 5. As a result, a second press while the first sign-out is in flight sends a second `SignOut` effect, which is harmless.
- **Static labels and headings are written in `app`.** These are "Starting…", "Welcome to Encore", the first-run explanation, "Sign in to Spotify", "Client ID", "Redirect URI", "Sign in", "Waiting for you to sign in in your browser…", "Cancel", "Loading…", "Previous", "Play", "Pause", "Next" and "Sign out" (`session/mod.rs:14-53`, `playback/mod.rs:20-57`). They are presentation that depends on no condition other than the screen or the action the view model gives. Every text that depends on state (failures, notices, "No active device", "Nothing to show", stale and command errors) comes from `core`.
- **No visibility events are sent.** `main.rs:78-83` subscribes to ticks only. This is a platform limitation recorded in the comment, not a decision: `core` keeps its default of visible.

### 7. Third-party types stop at the crate that owns them

**Verdict: holds.**

- `grep -rnE "rspotify|librespot" crates/core crates/app --include='*.rs' --include='Cargo.toml'` finds nothing.
- `grep -rn iced crates/core crates/spotify --include='*.rs' --include='Cargo.toml'` finds nothing.
- The public surface of `encore-spotify` is `adapters()`, `SessionAdapter` and `PlaybackAdapter` (`lib.rs:5-20`). Their fields are private, and everything else is `pub(crate)`, so no `rspotify`, `keyring` or `tokio` type leaks.
- `cargo tree -p encore-app -e normal --depth 1` lists `encore-core`, `encore-spotify` and `iced`.

### 8. One capability, one domain; one domain, one name

**Verdict: holds.**

- The capabilities of this change are under `specs/`: `authentication`, `now-playing` and `playback-control`. In the table of `docs/domains.md`, `authentication` belongs to `session`, and the other two belong to `playback`.
- Each of the three crates has `session/` and `playback/` under `src/`.
- The other modules are allowed:
  - `core/src/shared/` and `core/src/shell/`, which the rules name;
  - `spotify/src/shared/`, allowed by the amended rule 2;
  - in `app`, the composition files `main.rs`, `effects.rs` and `trace.rs`, which are not domains.

## Known gaps

These gaps are accepted for this change. Each is recorded with where it shows and where it goes next.

- **A failed keyring delete at sign-out leaves the Session restorable (F3).**
  - Where: `spotify/src/session/adapter.rs:104-109`.
  - If `delete_refresh_token` fails, the failure is only logged. The user sees the sign-in screen, but the next launch restores the Session without a sign-in. That contradicts the "Sign out" scenario, in the case the spec does not cover: a keyring delete that fails.
  - Closing it needs a fallible `session::Port::sign_out` and spec text for the message to show.
  - To raise in `harden-error-handling` (GitHub issue #13).
- **A failed write of a rotated refresh token is only logged (F4).**
  - Where: `spotify/src/session/adapter.rs:120-131`.
  - Spotify rotates refresh tokens obtained with PKCE. If storing the new one fails, the keyring keeps a token Spotify no longer honours. The next launch then shows "Your session has ended", with no warning at the time of the failure.
  - Checked during 8.2.
- **A result from a previous Session can be applied to the next one.**
  - From `design.md` (decision 3, known gap): after a quick sign-out and sign-in, a fetch or command result still in flight from the previous Session is applied to the new one.
  - Closing it means tagging effects with a Session generation. The window is a fraction of a second.
  - Left for `harden-error-handling`.
- **No window-visibility events are sent.**
  - Where: `app/src/main.rs:78-83`. `iced` 0.14 reports no visibility, minimised or occlusion change on Wayland, so `app` never sends `playback::Message::WindowVisibilityChanged`. `core` keeps its default of visible.
  - Consequence: polling continues once per second while the window is hidden. The freshness requirement still holds. However, the scheduler's rule of not fetching while hidden and fetching at once when the window is shown again (task 3.5, design decision 5) is exercised only in tests, not in the running application. The "Window shown again" scenario holds trivially, since the window is never seen as hidden.

## Not verified on macOS

Everything below was only reasoned about. No macOS build, run or test took place, and the only installed Rust target is `x86_64-unknown-linux-gnu`, so not even `cargo check --target aarch64-apple-darwin` was run.

- **Build.** It is not known whether the workspace compiles and links on macOS. That covers `iced` 0.14 with features `wgpu`, `tiny-skia`, `wayland` and `x11` (the last two are expected to be ignored on macOS), `keyring` 4.2, and `rspotify` with `reqwest-rustls-tls`. It is also not known whether the Xcode command-line tools are enough.
- **Keyring.** `cargo tree --target aarch64-apple-darwin` resolves `keyring` to `apple-native-keyring-store` (`security-framework`). Not verified:
  - that `keyring::Entry::new("encore", "spotify-refresh-token")` reaches the login Keychain without further setup;
  - whether the unsigned binary triggers a Keychain access prompt, and whether every rebuild prompts again;
  - how a denied prompt maps to `KeyringUnavailable` (`spotify/src/shared/credentials.rs`).
- **Config path.** `ProjectDirs::from("", "", "encore")` (`spotify/src/session/config.rs:36`) is expected to give `~/Library/Application Support/encore/config.toml`. Neither the path nor the directory creation was observed.
- **Browser opening.** It is not verified that `open::that_detached` (`spotify/src/session/adapter.rs:92`) opens the default browser and returns at once, or that the authorization page and the "return to Encore" page show correctly in Safari.
- **Loopback listener.** Not verified on macOS:
  - that binding `127.0.0.1:8898` works (`spotify/src/session/listener.rs`);
  - that a port held by another program yields `ErrorKind::AddrInUse`, and so `AddressInUse`, given the BSD `SO_REUSEADDR` semantics of `tokio`'s bind;
  - whether the application firewall prompts on bind;
  - that the port is freed when the sign-in is aborted.
- **TLS.** It is not verified that `rustls` validates `accounts.spotify.com` and `api.spotify.com` with the root certificates bundled with `rspotify`/`reqwest` on macOS.
- **Window and events.** Not observed:
  - the window titled "Encore" opening and drawing (Metal through `wgpu`, or the `tiny-skia` fallback);
  - the 250 ms tick subscription;
  - selecting and copying the redirect URI from the read-only text input;
  - keyboard submission of the Client ID.
- **Visibility.** `app` sends no `WindowVisibilityChanged` on any platform (`app/src/main.rs:78-83`). macOS might report occlusion where Wayland does not; this was not explored, so polling continues while the window is hidden.
- **`spawn_blocking` keyring calls and the Tokio runtime inside `iced`.** They are only verified on Linux.

## Glossary

Terms added to `GLOSSARY.md` in this review: **Redirect URI**, **Credentials**, **Playback State**, **Command** and **Stale**.

These candidates were considered and not added:

- **Starting**, **Loading**, **first-run screen** and **now-playing view** name screens or states of the user interface, not domain concepts.
- **Client ID**, **Session** and **Active Device** were already defined.
- **Keyring** is the operating system's facility and is used only through **Credentials**.
- **Premium** is Spotify's product name.
