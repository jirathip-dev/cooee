# cooee Mac notch island (#1287)

## Summary
Decision: a black pill grows out of the MacBook notch. Compact, it shows the active bots' birds on the notch's left and the top turn's clock (or `ask` in red) on its right. Hovering expands it into two tabs, Needs you and Running, with cards inside: approvals and asks are answered there in one click, and a running turn shows the iOS island's content with Stop.
Screens: compact, expanded running, expanded approval (with an ask under it), no-notch bar; each at 1440 and 390, dark and light.
Open questions: (1) should a pending approval open the island by itself, or only turn the right side red until you hover? This design opens it, as the issue says. (2) Should "Always allow…" be offered in the island, or only Allow and Deny, with "always" kept in the app?

Preview-only: a Swift package of its own, drawing on CooeeUI through `@testable import CooeeUI`. Its pieces are
`IslandExpanded`, `IslandMark`'s `FigureView`, `IslandTrailing`, `StopButton`, `Kicker`, `Palette.cooeeDark`
(#1268) and the Metal bird stills (#1229), with #124's `Fixtures.persona`. It has no AppKit panel, no API
client and no app logic, and nothing in the app links it. `swift test` in this folder writes every PNG at 2×.

## The images (`<frame>-<width>-<mode>.png`)

The 1440 frames show a 1440-point MacBook's top edge: the menu bar, an app window and the island over it. The 390
frames are the same scene cropped to the island. The `-light` frames use a light desktop; the pill stays black, like
the hardware notch.

| PNG | shows | decision |
|---|---|---|
| `compact-1440-*`, `compact-390-*` | Analyst and Planner are running. Their birds overlap on the notch's left (up to 3, the top one in front), and Analyst's clock `2:14` is on the right. | Compact is the notch widened by two 52-pt wings, with the same height. The left wing shows who is active; the right shows the top item's state (clock › `ask` › `replied`), as on the iOS compact island (`IslandTrailing`). Pure #000, flared into the menu bar like the hardware, so it reads as one shape. |
| `expanded-running-1440-*`, `expanded-running-390-*` | Hovered: the compact row stays at the notch, with the **Running 2** tab under it. The top card is iOS's `IslandExpanded` for Analyst (bird, thread · machine, clock, last output line in mono, `6 tools`, **Stop**). Planner is a one-line row below it. | Expanded is the same content as the iOS expanded island, reused as is, on #141414 cards inside the black pill (380 pt wide, 26-pt bottom corners). The top turn gets the full card; the others get one line each. Clicking a card opens its chat in the main window; Stop is the only other control. The pointer leaving the pill closes it back to compact. |
| `expanded-approval-1440-*`, `expanded-approval-390-*` | Researcher's fetch approval (waited `12m`, the exact URL in mono), with the hub's own options: **Always allow fetch on sec.gov**, **Deny**, **Allow**. Under it is Planner's ask with its own choices, **Hold** and **Ship today**. The right wing reads `ask`, and the tab is **Needs you 2**. | A pending hub approval opens the island on **Needs you**, newest-waiting first. The buttons are the request's own options (Allow, Deny and its own extras, such as the hub's always-allow); an ask shows its choices the same way. The affirmative option is the one filled button. Options that don't fit on one line wrap: the long ones go above a Deny · Allow row. Each card is bound to its request id. When a request is superseded, its card is replaced, and a click on the stale card is refused, never applied to the new one. |
| `no-notch-1440-*`, `no-notch-390-*` | An external display (no notch). A black bar sits centred in the 24-pt menu bar: the top bird, `Analyst`, `2:14`, `+1`. | With no notch, the island is a thin bar at the top centre, on the display that has the menu bar. It expands down the same way as on a notched display. |

## Not drawn: lock handoff

While the Mac is locked or its screen is asleep, the island is hidden, and the turn goes to the iPhone's Live
Activity (`LiveActivityCard`, unchanged). On unlock the island comes back in the state the turn is in, and the Live
Activity ends, or goes quiet if the phone is in use. One turn is never on both at once. Nothing new is drawn for
this; the frames above are the Mac side and `apple/design/native-surfaces` is the phone side.

## For impl

- The panel is a borderless `NSPanel` at `mainMenuWindow + 3`, on all Spaces and over full-screen apps. It ignores
  the mouse until the pointer is over the pill. The notch width comes from `auxiliaryTopLeftArea` and
  `auxiliaryTopRightArea`.
- The states hidden → compact → expanded live in a pure reducer with no AppKit. Its events: turn started, ended,
  approval pending, answered, hover in, hover out, lock, unlock.
- `Pill`/`PillShape`, `Flock`, `RequestCard` and the tabs move into CooeeUI next to `SurfaceIsland.swift`.
  `IslandExpanded` and `IslandTrailing` are used as they are.

## Renders

`1287-notch-island/` at 0484cb9
