# Cooee Rules

1. **Ardia Architecture**: All business logic, persistence, networking, typed API models, and 3D bird `wgpu` rendering live in Rust (`crates/`). Apple (`apple/`) is a thin SwiftUI (`@Observable`) shell.
2. **No Blocks / No TCA / No Swift PlushKit**: Never add `blocks`, `BlocksUI`, `BlocksSnapshot`, `ComposableArchitecture`, or `plush-kit` to Rust or Swift manifests. The one allowed trace is the serde `alias = "blocks"` on `Agent::cards`, which reads a legacy `agent.toml`'s `blocks` key as `cards` (parity, rule 3); nothing writes it.
3. **100% Parity**: Every ported feature must preserve 100% behavioral and visual parity with `docs/parity.md`, `docs/design/`, and `~/forge/cooee-legacy.git` (`0d9aba0a`).
4. **3D Birds are First-Class**: Procedural 3D SDF birds (`crates/cooee-birds`) must match the visual fidelity, species catalog, animations, and haptics of `assets/birds/`.
5. **Clean Verification**: Every PR passes `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and Apple `swift test` / simulator screenshot checks for UI slices.

6. Keep Rust, TypeScript and TSX source and tests free of comments except a single line of public API documentation, `// SAFETY:` directly above unsafe code and issue-linked `// TODO(#N)` notes (enforced by: core/arch). See [public API contracts](../docs/public-contracts.md) for field and error semantics.
7. **Multi-Surface Parity**: Every user-facing feature, UI change, or core model change, unless explicitly scoped (`desktop:` or `ios:`), MUST be kept in parity across `crates/cooee-core`, `crates/cooee-ffi`, macOS GPUI (`crates/cooee-desktop`), and the thin SwiftUI iOS/iPad app (`apple/`).
8. **GPUI 0.3.0 Launch**: Never wrap `cx.open_window(...)` in `drop(...)`: it returns a `Task`, and dropping it cancels the window. Always call `.detach_and_log_err(cx)` on it, call `cx.activate(true)`, set a window title (`TitlebarOptions::title`), and register quit handling with `cx.on_window_closed(|cx, _| cx.quit()).detach()`.
