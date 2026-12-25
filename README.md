# cooee

Your own AI agents that feel alive, remember you, and get things done while you are away — on the AI plans you already pay for, with memory and secrets staying home on your Mac.

## Core Pillars

1. **Alive 3D Birds**: Procedural 3D SDF birds (Galah, Budgie, Cockatoo, Wren, etc.) rendered via pure-Rust `wgpu` (`crates/cooee-birds`) onto `CAMetalLayer` (iOS/iPadOS/macOS) and desktop GPUI, showing idle, thinking, working, speaking, hatching, and needs-you states with pet/poke haptics.
2. **Calm chat**: One design for Mac and iPhone in [docs/design](docs/design/README.md): soft reply bubbles, a live bird in the header, files and pages beside the chat, and plain cards for anything that needs you.
3. **Ardia / Discord Phoenix Core**: One Rust core (`cooee-core`, `cooee-server`, `cooee-birds`, `cooee-ffi`) backing SwiftUI on iPhone and iPad, and GPUI on Mac. Zero `blocks`, zero TCA, zero cloud lock-in.
4. **Bots with their own computer** (being built for v1): Bots will work on a separate Linux computer. You can watch or step in, and your own computers stay off until you allow them.

## Documentation

- [Architecture](docs/architecture.md)
- [Design: every v1 screen](docs/design/README.md)
