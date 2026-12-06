# Encore

Encore is a native desktop application for listening to Spotify, written in Rust with the [iced](https://iced.rs) GUI toolkit. It is not a web app and embeds no webview.

Today it is a Remote Control: once signed in, it shows what is playing on the Active Device (track, artists, album, progress) and steers it with play, pause, next and previous. Audio from Encore itself (the Local Device), choosing between Devices, the library and search come later.

Linux (KDE Plasma, Wayland) is the verified platform; nothing in the code should prevent a macOS build.

## Before you start

- A Spotify account. Playback commands need Spotify Premium.
- Your own Client ID. Encore ships without one: each user creates their own app in the Spotify Developer Dashboard.

### Create your app in the Spotify Developer Dashboard

1. Sign in at <https://developer.spotify.com/dashboard> with your Spotify account.
2. Choose **Create app**. Give it any name and description of your own (avoid putting "Spotify" in the name).
3. Under **Redirect URIs**, add exactly:

   ```
   http://127.0.0.1:8898/callback
   ```

   Spotify requires an exact match, so do not use `localhost` or another port.
4. Under the APIs used, select **Web API**, accept the terms and save.
5. Open the app's **Settings** and copy its **Client ID**. No client secret is needed.

An app in development mode only accepts the accounts listed under its **User Management**; the account that created it is always allowed.

On first launch Encore asks for the Client ID, then opens your browser to sign in. Encore listens on `127.0.0.1:8898` only while waiting for the browser. The Client ID is kept in Encore's config file, and the Session survives restarts through the system keyring.

## Build and run

You need a stable Rust toolchain ([rustup](https://rustup.rs) picks the right one from `rust-toolchain.toml`).

```sh
cargo build --release
./target/release/encore
```

or, in one step, `cargo run --release --bin encore`.

Run the tests, including the architecture test that keeps the rules of `docs/domains.md`:

```sh
cargo test --workspace
```

## Where to read next

- [GLOSSARY.md](GLOSSARY.md): the vocabulary used in code, specs and discussions (Device, Active Device, Local Device, Remote Control, Session, Client ID).
- [docs/domains.md](docs/domains.md): how the code is cut into crates and domains, and the rules every change respects.
- [docs/adr](docs/adr): architecture decisions, such as why iced.
- [openspec](openspec): the specs and the changes in progress.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT licence](LICENSE-MIT), at your option.
