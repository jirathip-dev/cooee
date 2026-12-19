# cooee menu bar extra (#1288, was #659)

## Summary
Decision: the Cooee bird mark sits in the Mac menu bar as a monochrome template image, with a small dot cut into its
corner only while a bot needs you (an ask or approval) or the hub is unreachable. Its dropdown is a compact native-style
menu on the neutral palette (#1268): `Recent Bots` (each bot's small avatar, a group's avatar stack, a dot while it runs
a turn or has unread messages), a divider, `Open Cooee`, `Settings… ⌘,`, a divider, `Quit Cooee`. A row opens its chat
in the main window; `Open Cooee` brings the main window forward; `⌘,` opens Settings. The phone pairing QR moved to
Settings › Devices (`../v2-settings/mac-devices.png`).

## The images

`Tests/CooeeUITests/Frames/MenuBar.swift` renders the menu bar icon over the dropdown and checks each PNG;
`COOEE_RECORD=1 swift test --filter MenuBarFrames` in `apple/` rewrites them.

| PNG | state |
|---|---|
| `empty-dark`, `empty-light` | No bots yet (or not paired): the header, `No chats yet`, then the commands. No dot. |
| `bots-dark`, `bots-light` | Several bots and a group: Chief is live (green dot), Researcher has unread messages (blue dot). No dot on the icon. |
| `unreachable-dark`, `unreachable-light` | The hub is unreachable: the same kept rows, and the icon's dot. |

## Renders

The #659 design's renders are on the `design` branch at `659-apple-menu-bar/` (32d0b80).
