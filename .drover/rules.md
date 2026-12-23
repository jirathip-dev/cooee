# Cooee Rules

1. **Ardia Architecture**: All business logic, persistence, networking, typed API models, and 3D bird `wgpu` rendering live in Rust (`crates/`). Apple (`apple/`) is a thin SwiftUI (`@Observable`) shell.
2. **No Blocks / No TCA / No Swift PlushKit**: Never add `blocks`, `BlocksUI`, `BlocksSnapshot`, `ComposableArchitecture`, or `plush-kit` to Rust or Swift manifests. The one allowed trace is the serde `alias = "blocks"` on `Agent::cards`, which reads a legacy `agent.toml`'s `blocks` key as `cards` (parity, rule 3); nothing writes it.
3. **100% Parity**: Every ported feature must preserve 100% behavioral and visual parity with `docs/parity.md`, `docs/design/`, and `~/forge/cooee-legacy.git` (`0d9aba0a`).
4. **3D Birds are First-Class**: Procedural 3D SDF birds (`crates/cooee-birds`) must match the visual fidelity, species catalog, animations, and haptics of `assets/birds/`.
5. **Clean Verification**: Every PR passes `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and Apple `swift test` / simulator screenshot checks for UI slices.

6. Keep Rust, TypeScript and TSX source and tests free of comments except a single line of public API documentation, `// SAFETY:` directly above unsafe code and issue-linked `// TODO(#N)` notes (enforced by: core/arch). See [public API contracts](../docs/public-contracts.md) for field and error semantics.
