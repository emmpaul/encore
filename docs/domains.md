# Domains

How Encore's code is structured, and the rules every change must respect. Vocabulary: domain terms come from [GLOSSARY.md](../GLOSSARY.md); design terms (**module**, **interface**, **seam**, **adapter**, **depth**) are used in the sense of deep-module design: a module is deep when a lot of behaviour sits behind a small interface.

## Two axes

The code is cut along two axes.

- **Layers are crates.** The compiler enforces which way dependencies point.
- **Domains are modules inside each crate.** The same domain names appear in all three crates, so everything about one domain is found under the same name everywhere.

```
crates/
  core/      encore-core      decisions      no GUI, no runtime, no network
    src/
      session/        playback/        devices/  ...   one module per domain
      shared/         types used by several domains
      shell.rs        composes the domains into one application state
  spotify/   encore-spotify   adapters       talks to Spotify and the OS
    src/
      session/        playback/        devices/  ...   same names
  app/       encore-app       rendering      iced views, wiring, the binary
    src/
      session/        playback/        devices/  ...   same names
```

Dependencies point inward only: `app` → `spotify` → `core`, and `app` → `core`. `core` depends on nothing of ours.

## The domains

Each domain owns one or more OpenSpec capabilities. A capability belongs to exactly one domain.

| Domain | What it is about | Capabilities | Arrives with |
| --- | --- | --- | --- |
| **session** | The Client ID, signing in and out, keeping the Session across restarts | `authentication` | `add-remote-control-skeleton` |
| **playback** | What is playing on the Active Device and steering it | `now-playing`, `playback-control`, later `queue` | `add-remote-control-skeleton` |
| **devices** | The Devices on the account, which one is the Active Device, and the Local Device | `device-selection`, `local-playback` | `add-device-selection` |
| **library** | What the user has saved, and their playlists | `library`, `playlists` | `add-library` |
| **catalog** | Finding and opening things in Spotify's catalogue | `search`, `catalog-browsing` | `add-search` |
| **shell** | What belongs to the application as a whole: navigation between views, settings, shortcuts, desktop integration | `settings`, `keyboard-shortcuts`, `desktop-integration` | from the start, grows later |

`shell` is not a domain like the others: it is the only module allowed to know all of them.

## The interface of a domain

In `core`, every domain presents the same small interface, and nothing else is public:

| Item | Role |
| --- | --- |
| `State` | Everything the domain remembers. Fields are private. |
| `Message` | What can happen to it: user intents, results from the outside, time. |
| `Effect` | What it needs done outside, as plain data. |
| `update(&mut State, Message) -> Vec<Effect>` | The only way its state changes. Pure: no I/O, no clock, no runtime. |
| `view_model(&State) -> ViewModel` | Everything the GUI may show, including which controls are enabled. |
| one port trait | What the outside must provide to carry out the domain's effects. |

Everything else (how progress is interpolated, when a fetch is due, how an optimistic command is reconciled) is implementation, private to the module. This is where the depth is: a caller learns six items and gets all of the domain's behaviour.

**The interface is the test surface.** Tests send messages and assert on returned effects and on the view model. A test that needs to reach past the interface means the module has the wrong shape; fix the shape, do not widen the visibility.

## Seams

There are exactly two kinds of external seam.

1. **The port trait of each domain** (`core` ↔ `spotify`). Two adapters exist for each: the real one in `encore-spotify`, and an in-memory fake used by `core`'s tests. Two adapters make it a real seam.
2. **The view model of each domain** (`core` ↔ `app`). `app` renders it and turns user input into messages. It decides nothing.

Do not add a seam where nothing varies. A trait with one implementation and no fake is not a seam, it is indirection: use a plain function or a private module instead.

## Rules

These hold for every change. A change that needs to break one says so in its design and updates this file.

1. **A domain never reaches into another domain.** In any crate, code under `session/` does not import from `playback/`, and so on. Only `shell` (in `core`) and the composition code in `app` see several domains.
2. **What two domains both need lives in `shared/`.** In `core`, types only (for example the error enum for Spotify failures, a track, a device name). In `spotify`, `shared/` may also hold the adapter infrastructure that several adapters use: the authenticated connection to Spotify, the keyring store, and the extraction of library errors into the shared error enum. Neither may hold behaviour that belongs to a domain, nor any decision about what the user sees.
3. **Domains talk through `shell`.** When something in one domain matters to another (playback learns that the Session has ended), the first returns it as an effect or exposes it in its interface, and `shell` passes it on as a message to the second.
4. **`core` stays pure.** No `iced`, no `tokio`, no `rspotify`, no file or network access, no reading the clock. Time arrives in messages.
5. **`spotify` holds no decisions.** An adapter translates: library types into `core` types, library errors into the shared error enum. If an adapter contains an `if` about what the user should see, that logic belongs in `core`.
6. **`app` holds no decisions either.** A view is a function of a view model. If a view computes whether a button is enabled, that logic belongs in `core`.
7. **Third-party types stop at the crate that owns them.** `rspotify` and `librespot` types never appear in `core` or `app`; `iced` types never appear in `core` or `spotify`.
8. **One capability, one domain; one domain, one name.** A new capability is assigned to a domain in the table above before its spec is written. A new domain gets a row in the table and the same module name in all three crates.

## How the rules are kept

- **By the compiler**: crate dependencies (rules 4 and 7), and module privacy (only the interface items of a domain are `pub`).
- **By a test**: an architecture test in the workspace fails when a file under one domain's directory imports another domain, or when `encore-core`'s dependency tree contains a GUI, runtime or network crate (rules 1 and 4).
- **By review**: rules 5 and 6. Reviews of a change check them explicitly.

## Adding a feature

1. Find the domain in the table. If none fits, add a row first.
2. Write the spec for the capability under that domain.
3. In `core/<domain>/`: tests through the interface (red), then the behaviour (green).
4. In `spotify/<domain>/`: the adapter for any new effect, with tests for its translations.
5. In `app/<domain>/`: render the new parts of the view model.
6. If another domain is affected, the wiring goes in `shell`, with its own tests.
