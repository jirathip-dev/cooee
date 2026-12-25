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
  - SwiftUI (`@Observable`, Liquid Glass `.glassEffect(.regular.interactive())`) for iPhone and iPad, following `docs/design/`.
  - **Zero `blocks` / `BlocksUI` / `BlocksSnapshot`**, **zero TCA (`ComposableArchitecture`)**, **zero Swift `plush-kit`**.
- **Mac app (`crates/cooee-desktop`, GPUI)**:
  - Reuses `cooee-proto`, `cooee-voice`, `cooee-ffi`'s client and `cooee-birds` directly in Rust.

## Reference Archive

The complete prior repo (2.6 GB history, 43 MB high-res design PNGs, and all working Rust/Swift reference implementations) is archived read-only on Mini at `~/forge/cooee-legacy.git` (`staging` = `0d9aba0a`). Read it for how a feature worked. Its designs are out of date; `docs/design/` is the only design source.

## Commands

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

GitHub also checks on Linux, where the Mac-only screens are left out, so what only they use counts as unused. On a Mac,
run this after a change to `crates/cooee-desktop`, and put `#[cfg(target_os = "macos")]` on what it names:

```bash
RUSTC_WRAPPER= cargo-zigbuild clippy --workspace --all-targets --locked --target-dir target/linux --target x86_64-unknown-linux-gnu -- -D warnings
```

iPhone and iPad, on a Mac. The Gatekeeper check has no Swift gate, so run these yourself for a change under `apple/` or
`crates/cooee-ffi`:

```bash
bash scripts/build-apple-ffi.sh --platforms macos,ios-sim   # after any change the apps see in cooee-ffi
cd apple && swift test
xcodebuild -project Cooee.xcodeproj -scheme Cooee -destination 'generic/platform=iOS Simulator' ARCHS=arm64 CODE_SIGNING_ALLOWED=NO build
```

To see a screen with sample data, start the app in the simulator with `-fixtures`. Add `-chat <id>`, `-panel` or
`-settings <page>` to open one.

## Rules

- Where code goes: [Features](docs/architecture.md#features). One folder for each feature, with the same name in both apps.
- How to add a panel part, a Settings page or a sheet: [Adding to a feature](docs/architecture.md#adding-to-a-feature).
- Invariants: `.drover/rules.md` and `.drover/arch.toml`.
- Never reintroduce `blocks`, `BlocksUI`, `ComposableArchitecture`, or handwritten Swift Metal `PlushKit`.
