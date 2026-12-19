# cooee native app v1: the screens (#124)

Drawn in SwiftUI (`apple/Sources/CooeeUI/`), fed by fixtures shaped like the API (`docs/README.md`). No networking. Each PNG is the
real view, rendered by `swift run shots` (in `apple/`) with SwiftUI's `ImageRenderer`.

**How these were made, and how they differ from a simulator shot.** This host has the Command Line Tools but no Xcode
(installing it is a host change this lane may not make). So there is no simulator and no `xcodebuild` here. The
renders draw the same views on macOS as *stills* (`Look.still`). In a still, scroll views become clipped stacks.
**Liquid Glass is a stand-in**, because `ImageRenderer` leaves `glassEffect` out: a tinted fill with a light rim, and a
blur behind the menu and the Approve prompt. On a device the same views use `.glassEffect(.regular.interactive())`.
The phone frames are 402 × 874 pt (iPhone 17) at 2×, with the status bar, island and home indicator drawn. The Mac
frames are the window's content at 2× with its traffic lights drawn. Simulator screenshots come from the `apple-nightly` pipeline
(`.drover/pipelines/apple-nightly.toml`) or a Mac with Xcode 26.

Look: the Cooee palette (`Palette.cooeeDark`, `.cooeeLight` in `Theme.swift`).

## iPhone 17, dark and light (`-dark.png`, `-light.png`)

| PNG | shows | decision |
|---|---|---|
| `sessions-390-*` | Chats, the server's sessions screen drawn by Blocks (#1375, #716's design): ⚙ (opens the menu) left and + (new chat) right, the pinned birds (76 pt, Chief's star, a dot while one has unread chats), then one row per bot: its bird, its last line toned by state, its time and one unread dot. | #716 |
| `chat-390-*`, `chat-390-dark-largest-text` | A chat, the server's chat screen drawn by Blocks (#1376, #716's design): back, the 88 pt bird over its name pill (opens its persona sheet), the chat's title, your message with its file, finished and running tool rows, **bold**, *italic*, a code block with Copy, the streaming reply, the working line with its time and stop, a queued line (send now, edit, remove), the composer's chips, then the pill composer: +, the field, mic and call. | #716 |
| `avatar-menu-*` | The avatar menu over the blurred Chats screen: who and where (`this iPhone · paired to host-a`), **Settings**: Look, Notifications, Sign-ins, Devices; then Machines (with Terminal) and Plugins, as rows only. | q954, q955 (their screens are v2) |
| `chat-streaming-*` | Before #1376 (kept for the record; no test draws it now): Analyst mid-turn: the persona header (avatar, name, the agent chip `Codex · gpt-5.5 ▾`), your message with its file, three tool calls folded into one row, agent markdown with **bold**, *italic* and a code block with Copy, the reply still streaming (`▍`), a running tool row, the **working pill with Stop**, a **queued message** (Send now, ×), an attachment, and the composer (`Queue a message`). | q955 chat: stream, composer, files |
| `chat-card-*` | Researcher waits on you: a **choice card** (Allow once · recommended / Always for sec.gov / Deny) in the chat. Asks are chat cards, not a tab. | q954 asks are chat cards |
| `chat-cards-more-*` | The other cards: a **config** card (a plugin's settings, Save), a **secret** card (masked, Face ID, "sent to the plugin only, never to the agent"), and a **run card** (what for, the command, its sha, folder, what it touches, Approve / Deny, `lapses in 11m`). | q955 cards |
| `chat-planner-*` | Planner's chat: its plugins' **Queue** and **Events** chips on a strip under the header (they open as sheets in v2), folded calendar tool rows, a status reply in markdown, and an **ask** as a choice card (Approve · recommended / Revise… / Reject). The strip keeps the header to one line however many plugins a persona has. | q954 plugins attach to a persona; asks are chat cards |
| `persona-*` | Chief's persona sheet: avatar and Edit avatar; Name; Agent (the plan's mark and `Opus 5.5 ▾`); Character; Instructions; Memory · 12 notes (three, Show all 12, Clear memory…); Space. | #116 q888/q893/q894, carried over |
| `pair-welcome-*` | First run: the mark, and the three ways in: **Scan QR**, **Nearby**, **Enter address**. A footnote for those with no server: get cooee for Mac, or run `cooee setup`. | q962, #124 onboarding |
| `pair-scan-*` | The camera with the viewfinder over the Mac's QR, `Found host-a · cooee 0.9`; Nearby and Enter address below as fallbacks. | |
| `pair-nearby-*` | Servers found on the LAN by Bonjour (`_cooee._tcp`): host-a, studio; still looking; a hint for Tailscale or far away. | |
| `pair-address-*` | Typing the address (`server.example.com`), Connect. | |
| `pair-code-*` | The server's own pair screen (#716), drawn by Blocks from `/screens/pair`: the bird over **Pair with host-a**, the six-digit code as six boxes, **Pair**, **Ask to pair**, then the device-key row. | #716 q6228 |
| `pair-wait-*` | The server's waiting screen: the bird in its needs pose, **Waiting for approval**, the check word with the time left, how to approve it, and Cancel, which asks first. Approved, declined and paired are the server's own text and buttons too. | #716 q6228 |
| `mac-pair-code`, `mac-pair-wait` | The same two screens in a Mac window. | #716 |

## Styles (q947, #141)

Every frame above is drawn in Modern, the one built-in style; `fitsInEveryPack` also draws each one under the
Terminal and Scene packs and fails if anything spills outside the frame (CI keeps the renders as the `snapshots`
artifact). The pack frames below now live in `apple/design/packs/<pack>/`, drawn by the `Packs` suite (#488, #513).
Since #514 each pack keeps one sheet: home, chat, a card, the persona panel and the four trust cards; the other
rows below and in the area READMEs name frames that are no longer recorded:

| PNG | shows |
|---|---|
| `style-terminal-home-dark.png` | Terminal: SF Mono throughout, the ASCII figures (`crates/cooee-server/src/look.rs`) in ruled boxes as avatars, the farm's state words, `# pinned`, `# chats`, `[g]` and `[+]`. |
| `style-terminal-chat-dark.png` | A Terminal chat: `> you`, `[ok]` and `o>_` tool rows, `~o= working`, bracketed buttons. |
| `style-terminal-card-dark.png` | A block-rendered choice card in Terminal: `## ask`, square edges, `[ Allow once ]`. |
| `style-terminal-persona-dark.png` | A sheet in Terminal: the persona sheet with `# headers` and ruled groups. |
| `style-scene-home-light.png` | Scene: the pinned personas are the farm's horses in their coats, acting their state, standing in the farm strip (`scene.svg`) with their names and words (`at the gate` in red); the chat list's avatars are their horses too. |
| `style-scene-chat-light.png` | A Scene chat: the persona's horse in the header. |
| `style-scene-card-light.png` | A block-rendered choice card in Scene: the pack's card with its edge. |

## Mac (a client only, #484)

| PNG | shows |
|---|---|
| `mac-connect.png` | The Mac app's first run, a **client only**: Connect to a server: Nearby (in the app a cooee answering on this Mac is listed first, as This Mac; the frame shows two others), an address, or scan its QR with the Mac's camera. |
| `sessions-1440-dark.png`, `sessions-1440-light.png` | The Mac window: the same Chats screen as the sidebar beside the open chat. iPad uses the same split. |
| `chat-1440-dark.png`, `chat-1440-light.png` | The same Blocks chat as `chat-390-*` in the Mac window, beside the Chats sidebar (#1376). |

## Queue in Scene (#181)

drover's Queue (`docs/design/queue-scene/fixtures/queue.json`, its times moved to the frame's now, the revise note's text
field left out because `ImageRenderer` cannot draw it) as the sheet's blocks.

| PNG | shows |
|---|---|
| `queue-scene-dark.png`, `queue-scene-light.png` | **Scene**: the `scene` block, a horse per lane in its place: #730 at the gate (red-ringed card), #655 refused at the fence (its own pose, q1244), the trail, the stable, grazing. The rows below carry the same horse. #730's needs-you round is folded open with the ask. |
| `queue-modern-dark.png`, `queue-modern-light.png` | **Modern**: no strip; the rows' figures are the farm pack's row sprites (`row-<state>.png`); #730 folded open (the rounds line, the lane, the ask's buttons, `lane chat ›`), #655 and the in-progress rows folded with their subtitle. |
| `queue-terminal-dark.png`, `queue-terminal-light.png` | **Terminal**: the ASCII figures, the dashed round line with a glyph per state, bracketed buttons; no strip. |
| `queue-mac-scene-dark.png`, `queue-mac-modern-dark.png`, `queue-mac-terminal-dark.png` | The Queue panel at 1440: the strip shows all seven lanes. |
| `queue-figures-modern-dark.png` | Modern's row figure for every lane state (working: edit, read, run; needs, fail, done, idle), cropped tight so a figure change shows. |

## Not drawn

- The CLI-only path (`scripts/install.sh`, `cooee setup` on Mac or Linux) prints the same pairing QR in the terminal (q962).
- Terminal, Machines and the Planner plugin's sheets (Queue, Events) are v2 (q955); only their entry points are drawn (`avatar-menu-*`, `chat-planner-*`).

## Rooms (#157, R4a, from the approved R0 design `docs/design/rooms/`)

| PNG | matches | shows |
|---|---|---|
| `room-dark.png`, `room-light.png` | `room-390-*` | The room mid-round: the header's stack, name and `4 members · 6 turns max`; the member strip in room order (Chief *replied*, Analyst *passed*, Researcher *replied*, Account Manager *replying*); the `Today 09:40` divider; attributed replies with `@Researcher` marked as a mention; Researcher's folded tools, "only you see these"; the round pill `Turn 4 of 6 · 2:14 of 10:00` with Stop. |
| `room-create-dark.png`, `room-create-light.png` | `create-390-*` | New room from Home's `+`: the name, Members 4 of 5 numbered in room order with ≡ to reorder, Planner offered, "A room holds 2 to 5.", the one-line cost note. |
| `room-member-dark.png` | `member-390-dark` | Researcher's sheet over the room: In this room (3rd of 4, ≡), Runs on, Sees, May ask outside rooms, Open persona, Remove. The prose line cut in q1081 is not drawn. |
| `room-home-dark.png` | `home-390-dark` | Rooms in Home's list as a 2×2 stack with `N members`; Analyst's linked exchanges hang under its chat, the depth-2 one under that (R4c). |
| `room-wide-dark.png` | `room-1440` | At 1440 the strip is the members pane: order, agent and machine, state, ≡ and drag to reorder, `+ Add a member`, the cost note. |
| `room-terminal-dark.png`, `room-terminal-wide.png`, `room-scene-light.png` | `room-terminal-*`, `room-scene-*` | The same room in Terminal and Scene. Terminal: each member's ASCII figure acts its state (`\o/` replied, `-.-` passed, `~o=` replying) with square state dots, `[■ Stop]`, and the owner's message as the bar block. Scene: the strip stands in the farm strip, each horse acting its state over its name card (in the stable, grazing, on the trail). |
| `room-mention-dark.png`, `room-mention-terminal-dark.png` | `mention-390-dark`, `mention-terminal-390-dark` | @mention (#176, R4b): `@Analyst check Q3 with @Re`. The popover lists the room's members: Researcher matched with `replies 2nd`, the others with their machine, Analyst dimmed as `mentioned`. The line above the field says who replies (**Analyst**, then **Researcher** reply, and anyone they @mention), the strip previews Analyst and Researcher *up next* and the others *waiting*, and the tokens are marked in the field and in sent messages. |

## Linked exchanges (#177, R4c, from `docs/design/rooms/`)

| PNG | matches | shows |
|---|---|---|
| `asked-dark.png`, `asked-light.png` | `asked-390-*` | Analyst's own chat: each `ask_persona` call a card, `Analyst asked Researcher`, the message, **Your note** and `✓ replied in 48s · with your note`, Open ›; a refused one in red, `Not sent: Analyst may not ask Account Manager`, Persona ›. The q1081 line "Only you see this…" is not drawn. |
| `linked-dark.png`, `linked-terminal-dark.png` | `linked-390-dark`, `linked-terminal-390-dark` | The linked thread `Analyst ⇄ Researcher`: the question, the owner-only tool row, the owner's note right-aligned as `Your note · to Researcher`, the nested depth-2 card, the reply, `returned to Analyst with your note · 48s`, the depth meter, both chats and the `Note to Researcher` composer. Terminal rules the card with the link bar and the note as the bar block. |
| `linked-wide-light.png` | `linked-1440` | The same at 1440, the exchange selected under its asker in the sidebar, the depth-2 one below it. `room-wide-dark.png` now shows the exchanges in the sidebar too. |
