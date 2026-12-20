# AGENTS.md

`cooee` is your own AI agents app that feels alive (3D procedural birds), remembers you, and runs locally on your Mac while pairing cleanly with iPhone, iPad, and Mac.

## Architecture (Ardia / Discord Phoenix pattern)

- **Single Rust Core (`crates/`)**:
  - `crates/cooee-core`: pure domain & runtime (personas, Chief, chat turns & streaming, typed `ChatCard` model, rooms, memory, FTS history, routines/heartbeats, pairing & P-256 trust, connectors, MCP proxy, secrets via `shed-secrets`, `shed-client` ACP integration, voice turn reducer).
  - `crates/cooee-server`: Axum HTTP + SSE + APNs server with typed JSON/REST endpoints (no server-driven UI / no `blocks`).
  - `crates/cooee-birds`: pure-Rust `wgpu` procedural 3D SDF bird renderer + rig ported 1:1 from `assets/birds/shaders/` & `assets/birds/metal-ref/`, targeting `CAMetalLayer` on Apple and desktop GPUI surfaces.
  - `crates/cooee-ffi`: UniFFI bridge exposing typed client state, SSE streams, and `CAMetalLayer` bird rendering to Swift.
  - `crates/cooee`: CLI & service runner (`setup`, `serve`, `pair`, `perf`).
- **Thin Native Apple UI (`apple/`)**:
  - SwiftUI (`@Observable`, Liquid Glass `.glassEffect(.regular.interactive())`) implementing the exact Grokbot UI design documented in `docs/design/`.
  - **Zero `blocks` / `BlocksUI` / `BlocksSnapshot`**, **zero TCA (`ComposableArchitecture`)**, **zero Swift `plush-kit`**.
- **Desktop GPUI (Phase 2, planned `cooee-desktop` crate)**:
  - Reuses `cooee-core` and `cooee-birds` directly in Rust.

## Reference Archive

The complete prior repo (2.6 GB history, 43 MB high-res design PNGs, and all working Rust/Swift reference implementations) is archived read-only on Mini at `~/forge/cooee-legacy.git` (`staging` = `0d9aba0a`). Consult `docs/parity.md` when porting any wave so every feature achieves 100% parity.

## Commands

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Rules

- Invariants: `.drover/rules.md` and `.drover/arch.toml`.
- Never reintroduce `blocks`, `BlocksUI`, `ComposableArchitecture`, or handwritten Swift Metal `PlushKit`.
