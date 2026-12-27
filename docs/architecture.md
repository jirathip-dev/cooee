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
| `crates/cooee-viewer` | The Mac app's page and file viewer: Apple's web view in a GPUI window. It loads nothing from the internet. It is the only desktop crate that may use `unsafe`, so `mac.rs` also asks macOS there: whether notifications are allowed, Touch ID or the password, and whether the owner is using the Mac. |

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

A call that needs the owner's proof first gets it from `features/devices/passkey.rs`: `prove` asks for Touch ID, or the
Mac's password, and signs only after that. Show it with `touch_button`, and say `Refused` next to the button. Make the call
with `Desk::call_proven`: leaving the server closes Touch ID, and nothing more is signed or sent. What Touch ID says names
the button that was clicked, and for a yes that lasts, all it covers. It shows every line of a command, says when text is
left out, and says when the ask is outside the bot's own space.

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

## Notifications

Every notification goes through `Hub::tell` (`crates/cooee-hub/src/hub/macs.rs`), which picks one place for it. While the
owner uses a Mac, only that Mac gets it, and of two Macs in use only the one touched last. While no Mac is in use, the
phones and every Mac get it.

A Mac holds `GET /api/v1/notifications/events` open and says it is in use with `POST /api/v1/notifications/here`, again
every 8 seconds. That lasts 20 seconds, and ends at once when its stream closes. A stream opened again gets what it missed
in the last 5 minutes, except from chats muted since.

Each ask has an alert of its own, tagged with its chat, session and card, so a click can only answer the card it was on.
Once the answer has gone through or the card is closed, every Mac gets `alert-over` and the ask is never sent again. An
answer the agent didn't take leaves the ask open, and the Mac that gave it says why.

A bot's ask is told in one line, `Brief` in `cooee-proto`: what it does, to what and where. Allow once and Deny are offered
only when that line says it all, the agent has a one-time yes and a one-time no, and the ask has shed's request id, so the
answer can't reach another ask. The line says it all only when `Brief` knows every part of the agent's input: one it doesn't
know counts as unsaid. A move, a search, a connector's tool, more than one file, a command that leaves its sandbox or an ask
outside a bot's chat has no Allow, and a click opens the chat.

A phone offers Allow by the same rule, but only when it needs no Face ID, as a phone's notification can't ask for it. Else it
offers Tell it why, which denies with a text, for an ask with shed's request id and a one-time no. A push names its chat and
newest message, and in `ask` the bot's own session and card, which is what an answer goes to: in a group they differ.

A saved rule or a mode answers by itself only with a one-time yes or an option the agent calls a rejection, and else the
owner is asked. An option's kind says what it does; its id never makes an allow a denial.

In the chat, a yes or a no that the agent keeps for later says "and don’t ask again" with the agent's own words for it. An
ask the agent gave no yes for has no Allow.

A group tells of its bots' finished and failed turns itself. A group bot's own session has only asks.

A finished reply doesn't go to the phones while the owner reads that chat. A phone reads the chat it streams. A Mac streams
its chat even when nobody is there, so it names the chat in front of the owner in `POST /api/v1/notifications/here`. On the
Mac itself, a chat in front counts as read only while the screen is unlocked and the Mac was used in the last 2 minutes.

## Bird Portrait Sheets

Still rows, Reduce Motion and Simulator previews in the Apple app draw from two sheets in
`apple/Sources/CooeeUI/Portraits/`. After changing the bird shader, rig or paints, regenerate them on a machine with
a GPU: `cargo run -p cooee-birds --example portraits`.

## Hard Bans

- **No `blocks` / `BlocksUI` / `BlocksSnapshot`**: Chat cards are a small typed `ChatCard` enum in `cooee-proto`; app screens use typed JSON endpoints + thin native SwiftUI views.
- **No TCA (`ComposableArchitecture`)**: Apple UI uses standard Swift 6 `@Observable` models backed by Rust core state.
- **No Swift `plush-kit` / duplicate Metal pipelines**: 3D birds compile once in `crates/cooee-birds` (`wgpu` WGSL) so iOS and the GPUI desktop app render identically.
