# cooee

Your own AI agents that feel alive, remember you, and get things done while you are away — on the AI plans you already pay for, with memory and secrets staying home on your Mac.

## Core Pillars

1. **Alive 3D Birds**: Procedural 3D SDF birds (Galah, Budgie, Cockatoo, Wren, etc.) rendered via pure-Rust `wgpu` (`crates/cooee-birds`) onto `CAMetalLayer` (iOS/iPadOS/macOS) and desktop GPUI, showing idle, thinking, working, speaking, hatching, and needs-you states with pet/poke haptics.
2. **Clean Grokbot Chat UI**: Thin native SwiftUI shell matching `docs/design/` — pill composer (`+`, field, mic, call), streaming markdown & code blocks, folded tool rows, interactive choice/config/secret/Face ID approval cards, pinned 76 pt birds, 88 pt chat header bird over name pill, and Liquid Glass chrome.
3. **Ardia / Discord Phoenix Core**: One Rust core (`cooee-core`, `cooee-server`, `cooee-birds`, `cooee-ffi`) backing thin native SwiftUI on iOS/macOS and GPUI on desktop. Zero `blocks`, zero TCA, zero cloud lock-in.
4. **100% Parity with `cooee-legacy`**: Full feature parity matrix tracked in [docs/parity.md](docs/parity.md), archived reference at `~/forge/cooee-legacy.git` (`0d9aba0a`).

## Documentation

- [Architecture](docs/architecture.md)
- [100% Parity Checklist](docs/parity.md)
- [Grokbot UI & Bird Design Specs](docs/design/v1/README.md)
