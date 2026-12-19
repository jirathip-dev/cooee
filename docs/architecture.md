# Cooee Architecture (Ardia Pattern)

Cooee follows the Ardia / Discord Phoenix split: **all business logic, state, networking, persistence, and 3D bird GPU rendering live in Rust; platform apps are thin native shells.**

## Workspace Layout

| Component | Role |
| --- | --- |
| `crates/cooee-core` | Pure Rust domain: personas, Chief, chat log & SQLite FTS, typed `ChatCard` (choice, run/Face ID approval, config, secret, chart/form), rooms (`ask_persona`), persona memory, routines/cron/webhooks/heartbeats, pairing & P-256 trust, connectors, MCP proxy, `shed-client` ACP integration, voice turn reducer. |
| `crates/cooee-server` | Axum HTTP + SSE + APNs server exposing typed JSON/REST endpoints (`/api/v1/*`) and event streams. Never serves generic UI block trees. |
| `crates/cooee-birds` | Pure-Rust `wgpu` procedural 3D SDF bird renderer + rig (WGSL port of `assets/birds/shaders/Birds.metal`, `Waveform.metal`, `Fullscreen.metal`, plus `BirdCatalog`, `BirdPose`, `BirdLife`, `BirdMoves`, `BirdHatch`, `StageScene`). Renders onto a `CAMetalLayer` on iOS/macOS and GPU surfaces on desktop. |
| `crates/cooee-ffi` | Thin UniFFI bindings bridging `cooee-core` + `cooee-birds` to Swift (iOS, iPadOS, macOS). |
| `crates/cooee` | Server/CLI binary (`cooee setup`, `cooee serve`, `cooee pair`, `cooee perf`, `cooee doctor`) with `farrier-service` launchd/systemd integration. |
| `apple/` | Thin SwiftUI app (`@Observable`) for iPhone, iPad, and Mac + Menu Bar, Widgets, Live Activities, Share Extension, App Intents, and on-device Voice (`WhisperKit` + `Kokoro` / Apple Speech). |
| `crates/cooee-desktop` | *(Phase 2)* GPUI desktop client reusing `cooee-core` and `cooee-birds` directly in Rust. |

## Hard Bans

- **No `blocks` / `BlocksUI` / `BlocksSnapshot`**: Chat cards are a small typed `ChatCard` enum in `cooee-core`; app screens use typed JSON endpoints + thin native SwiftUI views.
- **No TCA (`ComposableArchitecture`)**: Apple UI uses standard Swift 6 `@Observable` models backed by Rust core state.
- **No Swift `plush-kit` / duplicate Metal pipelines**: 3D birds compile once in `crates/cooee-birds` (`wgpu` WGSL) so iOS, macOS, and future GPUI desktop render identically.
