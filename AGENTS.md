# AGENTS.md

`cooee` is your own AI agents app that feels alive (3D procedural birds), remembers you, and runs locally on your Mac while pairing cleanly with iPhone, iPad, and Mac.

## Architecture (Ardia / Discord Phoenix pattern)

- **Single Rust Core (`crates/`)**:
  - `crates/cooee-proto`: the wire types clients and server share (API payloads, `Item`, `Body`, typed `ChatCard`, `Agent`, `Rule`, birds) and pure logic on them; no runtime dependencies.
  - `crates/cooee-{base,voice,store,auth,connectors,agents,routines}`: the runtime by domain: OS helpers, voice turn reducer, threads & FTS history, secrets & pairing (P-256), connectors & MCP proxy, personas & memory & `shed-client` ACP, routines/heartbeats.
  - `crates/cooee-core`: config, Chief, migrations, and all of the above re-exported as `cooee_core::…`.
  - `crates/cooee-{push,hub,http}`: APNs, the running threads, and the Axum HTTP + SSE routes with typed JSON/REST endpoints (no server-driven UI / no `blocks`); `crates/cooee-server` is the process that serves them.
  - `crates/cooee-birds`: pure-Rust `wgpu` procedural 3D SDF bird renderer + rig ported 1:1 from `assets/birds/shaders/` & `assets/birds/metal-ref/`, targeting `CAMetalLayer` on Apple and desktop GPUI surfaces.
  - `crates/cooee-ffi`: UniFFI bridge over `cooee-proto`, exposing typed client state, SSE streams, and `CAMetalLayer` bird rendering to Swift.
  - `crates/cooee`: CLI & service runner (`setup`, `serve`, `pair`, `perf`).
- **Thin Native Apple UI (`apple/`)**:
  - SwiftUI (`@Observable`, Liquid Glass `.glassEffect(.regular.interactive())`) implementing the exact Grokbot UI design documented in `docs/design/`.
  - **Zero `blocks` / `BlocksUI` / `BlocksSnapshot`**, **zero TCA (`ComposableArchitecture`)**, **zero Swift `plush-kit`**.
- **Desktop GPUI (Phase 2, planned `cooee-desktop` crate)**:
  - Reuses `cooee-proto`, `cooee-voice`, `cooee-ffi`'s client and `cooee-birds` directly in Rust.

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
