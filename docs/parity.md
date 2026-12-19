# Cooee 100% Feature & Visual Parity Matrix

Reference archive: `~/forge/cooee-legacy.git` (`staging` at `0d9aba0a`).
High-res design PNGs live in `cooee-legacy:apple/design/`; all 13 design README specs live in `docs/design/`, palette tokens in `docs/design/palette/`, and all 3D bird shaders/assets in `assets/`.

## 1. 3D Birds & Audio/Haptics Parity (100%)

- [ ] Procedural 3D SDF shader port (`assets/birds/shaders/Birds.metal`, `Fullscreen.metal`, `Waveform.metal`, `include/{BirdMap,BirdPose,BirdShape,Egg,Noise,SDF,Uniforms}.h`) -> pure-Rust `wgpu` WGSL in `crates/cooee-birds`.
- [ ] Full species catalog, plumage palettes, poses, idle/thinking/working/speaking/needs-you life animations, moves, egg hatching, and stage scene (`assets/birds/metal-ref/Bird*.swift`, `StageScene.swift`).
- [ ] `CAMetalLayer` host view on iOS/iPadOS/macOS with 60/120 fps animation and low-power idle throttling.
- [ ] Bird sounds + pet/poke Core Haptics (`assets/haptics/pet.ahap`, `poke.ahap`).
- [ ] Alternate bird app icons (Galah, Budgie, Cockatoo, Wren) & MenuBarMark (`assets/Assets.xcassets/`).

## 2. Clean Grokbot UI Design Parity (100%)

- [ ] **Palette & Look**: Cooee dark/light palette (`docs/design/palette/Theme.swift`, `Look+Style.swift`, `ToolKindLook.swift`), Modern Liquid Glass (`.glassEffect(.regular.interactive())`), Terminal & Scene look options.
- [ ] **Sessions / Home (`docs/design/v1/README.md`)**: Gear menu left, `+` new chat right, 76 pt pinned birds row (Chief star + unread dot), bot rows with live bird, state-toned last line, timestamp, unread dot.
- [ ] **Chat & Streaming (`docs/design/v1/README.md`, `docs/design/chat-format/README.md`, `docs/design/tool-rows/README.md`)**: 88 pt header bird over name pill (opens persona panel), streaming markdown (`**bold**`, `*italic*`, tables, diagrams, syntax-highlighted code blocks with Copy), folded/expandable tool rows with status sprites (`assets/sprites/`), working pill with elapsed time & Stop, queued messages (send now / edit / remove), kept unsent bubble on disconnect.
- [ ] **Composer v2 (`docs/design/composer-v2/README.md`)**: Pill composer (`+` attach/camera/files, growing field, slash commands, model/agent picker chips, mic dictation with Send/Stop, call button, voice notes hold/lock/cancel).
- [ ] **Interactive Chat Cards (`docs/design/v1/README.md`)**: Typed `ChatCard` rendering for Choice cards, Config cards, Masked Secret cards (Face ID), Run/Approval cards (command, sha, folder, expiry, Approve/Deny with Face ID), and Forms/Charts.
- [ ] **Personas & Panel (`docs/design/persona-panel/README.md`, `docs/design/agent-picker/README.md`)**: Avatar/bird picker, Name, Agent/Model picker (live provider model list), Character, Instructions, Memory list (Show all / Clear), Space, attached Connectors/Plugins strip.
- [ ] **Settings v2 (`docs/design/v2-settings/README.md`)**: Avatar menu, Look, Notifications, Sign-ins (inline Shed CLI login + per-provider usage windows), Devices & Pairing (QR, Bonjour `_cooee._tcp`, manual address, check word + Face ID approval, Passkeys), Plugins/Connectors (`docs/design/connectors/README.md`), Rules (`docs/design/rules/README.md`), and Shed Terminal (with key row on iOS & window on Mac).
- [ ] **Apple Native Surfaces (`docs/design/menu-bar/README.md`, `docs/design/notch-island/README.md`, `docs/design/native-surfaces/README.md`)**: Mac menu bar & global quick composer, Notch/Dynamic Island status, Home/Lock Screen widgets, Live Activities, Share Extension, App Intents, APNs push, TestFlight pipeline.

## 3. Rust Core, Server & CLI Parity (100%)

- [ ] **Shed ACP runtime & Providers**: `shed-client`, `shed-catalog`, `shed-skills`, `shed-secrets`, Claude/Codex/Gemini provider support, live model discovery, fallback & reliability.
- [ ] **Chat & Persistence**: SQLite thread store + FTS history search, message queueing, streaming SSE, gzip responses, crash/panic log & `/status` heartbeat, `cooee perf`.
- [ ] **Personas, Chief & Rooms**: Built-in Chief persona (`CHARACTER.md`, `INSTRUCTIONS.md`) + Chief tools (persona, room, routine, mcp_server, secret, access, config, look), multi-persona rooms & `ask_persona`, bounded `remember` & `history` tools.
- [ ] **Routines & Automation**: Cron schedules, file watchers, GitHub/webhook triggers, scripts, stall guards, heartbeats, Activity timeline & "While you were away" summaries.
- [ ] **Connectors & MCP Proxy**: Per-persona MCP server registry & proxy, built-in Gmail/Calendar connectors, Face ID approval proposals.
- [ ] **Security & Pairing**: P-256 device keys, passkey approval, QR + short code + local same-user Mac proof, Tailscale serve + direct LAN, macOS keychain secrets.
- [ ] **Voice v2**: Turn reducer in `cooee-core`, call audio engine, VAD & barge-in, WhisperKit STT + streaming TTS / Kokoro.
- [ ] **Setup CLI**: `cooee setup`, `cooee serve`, `cooee pair`, `cooee perf`, `farrier-service` launchd/systemd management.
