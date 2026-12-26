# Cooee Architecture (Ardia Pattern)

Cooee follows the Ardia / Discord Phoenix split: **all business logic, state, networking, persistence, and 3D bird GPU rendering live in Rust; platform apps are thin native shells.**

## Workspace Layout

| Component | Role |
| --- | --- |
| `crates/cooee-proto` | The wire types every client and the server share: `/api/v1` payloads and codec, chat `Item`/`Body`/`ChatCard`, `Agent`, `Rule`, `Note`, `BirdSpecies`/`BirdMood`, and the pure logic on them. No disk, network, crypto or SQLite. |
| `crates/cooee-base` | Small OS helpers: private atomic writes, hashes, the clock, output, child programs, TOML patches. |
| `crates/cooee-voice` | The voice reducer: dictation, calls, turns, spoken lines and the speech model's files, without audio. |
| `crates/cooee-store` | A chat's log folded from shed's events, the SQLite store, archives, FTS history search and the timings log. |
| `crates/cooee-auth` | Secrets (`shed-secrets`), paired devices, pairing codes and P-256 passkeys. |
| `crates/cooee-connectors` | The connector catalogue and sign-ins, MCP servers, cooee's own MCP server and the proxy. |
| `crates/cooee-agents` | What runs a persona: its folder, memory, rules, skills and mail; the `shed-client` ACP side, providers, accounts and models. |
| `crates/cooee-routines` | Routines, cron, webhooks, heartbeats and signed alerts. |
| `crates/cooee-computer` | The bots' computer: a Linux container with no network, the SSH way in, the filter that lets it reach the public web only, and one browser where each bot has its own window (`image/`). |
| `crates/cooee-core` | The runtime whole: config, Chief, `ask_persona`, profiles, logs, migrations, and every crate above re-exported as `cooee_core::…`. |
| `crates/cooee-push` | Outgoing calls (`curl`) and APNs: device tokens, alerts and Live Activity sends. |
| `crates/cooee-hub` | The threads as they run on shed: turns, rooms, approvals, Chief's tools. No HTTP. |
| `crates/cooee-http` | The Axum routes and SSE streams of `/api/v1/*`, their gate, the hooks and the crash log. Handlers are type-erased (`routing.rs`). Never serves generic UI block trees. |
| `crates/cooee-server` | The server process: opens the hub, listens and drains (`serve`, `serve_until`). |
| `crates/cooee-birds` | Pure-Rust `wgpu` procedural 3D SDF bird renderer + rig (WGSL port of `assets/birds/shaders/Birds.metal`, `Waveform.metal`, `Fullscreen.metal`, plus `BirdCatalog`, `BirdPose`, `BirdLife`, `BirdMoves`, `BirdHatch`, `StageScene`). Renders onto a `CAMetalLayer` on iOS/macOS and GPU surfaces on desktop. |
| `crates/cooee-ffi` | Thin UniFFI bindings bridging `cooee-proto` + `cooee-voice` + `cooee-birds` to Swift (iOS, iPadOS, and the Mac test host); it links no server runtime. |
| `crates/cooee` | Server/CLI binary (`cooee setup`, `cooee serve`, `cooee pair`, `cooee perf`, `cooee doctor`) with `farrier-service` launchd/systemd integration. |
| `apple/` | Thin SwiftUI app (`@Observable`) for iPhone and iPad, with Widgets, Live Activities, Share Extension, App Intents, and on-device Voice (`WhisperKit` + `Kokoro` / Apple Speech). |
| `crates/cooee-desktop` | The Mac app (GPUI), reusing `cooee-proto`, `cooee-ffi`'s client and `cooee-birds` directly in Rust. |
| `crates/cooee-viewer` | The Mac app's page and file viewer: Apple's web view in a GPUI window. It loads nothing from the internet, and it is the only desktop crate that may use `unsafe`. |

## Build Graph

`cooee-proto` is the one crate both sides stand on. Clients (`cooee-birds` → `cooee-ffi` → `cooee-desktop`) build beside the runtime (`cooee-base` → … → `cooee-core` → `cooee-server`), not behind it, so a change in the runtime doesn't rebuild a client. Put a type a client reads in `cooee-proto`; put anything that touches disk, SQLite, crypto or shed in the runtime crate that owns it.

Debug tests skip `F_FULLFSYNC`: a crate that writes files through `cooee-base` turns on its `unsynced` feature in `[dev-dependencies]` only. A release build always flushes.

## Features

Both apps are split by feature, and a feature has the same name in each: `crates/cooee-desktop/src/features/<name>` and
`apple/Sources/CooeeUI/Features/<Name>`.

| Folder | Holds |
| --- | --- |
| `features/` · `Features/` | One folder (or one file while it is small) for each feature: its state, screens, text and tests |
| `shared/` · `Shared/` | What several features use: theme, markdown, birds. It knows nothing of a feature or the window |
| `app/` · `App/` | The window or root view, the open server, and moving between features |

A feature owns its state, and the window only holds one value of it: `Desk` has `home: HomePane`, `chat: ChatPane` and `parts`;
`AppModel` has `push: PushModel` and `settings`, which holds a model each for sign-ins, devices and connectors.
Settings and every bot panel read what a bot may use from one `ConnectorsStore`, never from a copy of their own: each save
sends the bot's whole list, so an old copy would give back what the owner took away.

On iPhone a feature also declares the server calls it makes, in `<Name>Service.swift`; `App/PanelService.swift` lists them.
Its demo data and demo answers are in `Fixtures/Fixtures+<Name>.swift`, and `FixtureStore.swift` holds one value of them. In
`cooee-ffi` its calls are in `client/<name>.rs` and what they return is in `models/<name>.rs`. Three have
older names: `personas.rs` for a bot, `rooms.rs` for groups and `surfaces.rs` for notifications.

### Adding to a feature

Most new parts touch the feature's own folder and one line of a list. If a change needs more than that outside its
folder, say so in the PR.

Shared lists have one entry on each line, so two features added at the same time merge cleanly. Put a new entry where the
design or the alphabet says, not always at the end.

| To add | Mac | iPhone and iPad |
| --- | --- | --- |
| A part of the bot panel | A `<name>_section` that takes the panel's data, listed in `features/bot/panel.rs`. A single line goes in `OWN` there | A `<Name>Section` view with its own sheet, listed in `Features/Bot/PersonaPanelView.swift`. If it keeps state, a `<Name>Model` held by `PersonaPanelModel`, which fills it in `show`. `Features/Routines` is the example |
| A call about a bot | In the panel, `Desk::change_shown`: it reloads the panel after, and shows a failure in it. From a sheet or a page, `Desk::change_bot` with the bot's id: it reloads the panel if it shows that bot, and gives you the answer or the failure | A method on the feature's model, which shows its own failure. For a single call with no state, `PersonaPanelModel+<Name>.swift` in the feature's folder |
| A Settings page | A `static PAGE: Page` in the feature, listed in `PAGES` in `features/settings.rs` | A view in the feature, a case with its title and symbol in `SettingsSection.swift`, what its row says in `SettingsStatus.swift`, and a line in `detailView` in `SettingsView.swift` |
| A sheet | A type that implements `app::sheet::Sheet`, opened with `Desk::open_sheet`. `features/groups/create.rs` is the example. `text` is the field that takes the keys and `next` moves on at Tab. Return `true` from `lines` for text of several lines: Enter adds a line and Command-Enter submits. With pages inside it, return `true` from `back` when Escape or Cancel went back a page; `features/memory/sheet.rs` does. A field with a caret that moves takes its keys in `edit`, as `features/skills/view.rs` does. Show a secret with `typing::dots` | `.sheet` on the view that opens it, with `SheetHeader` for its title and buttons |
| State from the server | A type in the feature, with one field in `app/parts.rs`. Leaving a server clears it | A model in the feature, held by `SettingsModel`, `PersonaPanelModel` or `AppModel` |
| Cards, rows, small buttons, choices | `shared/card.rs` | `Shared/Controls/` |

On the Mac, `Desk::call` shows a failure in the window's error line; `Desk::call_handled` lets the feature handle it. An
answer from a server the owner has left is dropped.

### Adding a server call

A new call touches these places, each with its own file named after the feature and one line in the list beside it:

1. `cooee-proto/src/api/<name>.rs`: what is sent and answered.
2. `cooee-http/src/routes/<name>.rs`: the route. The work itself goes in the runtime crate that owns the data.
3. `crates/cooee/tests/api/<name>.rs`: a test against a real server on a fake shed.
4. `cooee-ffi/src/client/<name>.rs` and `models/<name>.rs`: the call for the apps. Then run
   `scripts/build-apple-ffi.sh`.
5. The Mac calls it with `Desk::call`. The iPhone lists it in `<Name>Service.swift`, with a demo answer in
   `Fixtures/Fixtures+<Name>.swift`.

State and rules that need no window go in a file without GPUI or SwiftUI, so their tests run anywhere. A file that uses
GPUI is built only on macOS, and so are its tests: run them on a Mac.

On the Mac every key goes through `Desk::key` in `features/chat/composer.rs`, first to the sheet, then to the field in
`Fields::active`, Settings, search and last the message. A new field needs no key handler of its own if it uses
`Desk::field` or a sheet. Give it item 0, unless it belongs to a card in the chat: a card's field closes when the card
is answered. `Desk::send_field` says what Enter does.

`.drover/arch.toml` lists what each crate and folder may use, and `core/arch` fails a change that points the other way.

## Bird Portrait Sheets

Still rows, Reduce Motion and Simulator previews in the Apple app draw from two sheets in
`apple/Sources/CooeeUI/Portraits/`. After changing the bird shader, rig or paints, regenerate them on a machine with
a GPU: `cargo run -p cooee-birds --example portraits`.

## Hard Bans

- **No `blocks` / `BlocksUI` / `BlocksSnapshot`**: Chat cards are a small typed `ChatCard` enum in `cooee-proto`; app screens use typed JSON endpoints + thin native SwiftUI views.
- **No TCA (`ComposableArchitecture`)**: Apple UI uses standard Swift 6 `@Observable` models backed by Rust core state.
- **No Swift `plush-kit` / duplicate Metal pipelines**: 3D birds compile once in `crates/cooee-birds` (`wgpu` WGSL) so iOS and the GPUI desktop app render identically.
