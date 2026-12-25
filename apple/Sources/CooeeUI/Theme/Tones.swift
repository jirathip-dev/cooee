// How the Rust core's tones, tool kinds and tool states look (from `docs/design`).
import CooeeFFI
import SwiftUI

extension Palette {
    /// A session row's last line.
    internal func color(_ tone: Tone) -> Color {
        switch tone {
        case .working: cyan
        case .needs, .warn: amber
        case .done: green
        case .fail: red
        case .mute, .plain: mute
        }
    }
}

extension Kind {
    /// The word a tool row leads with (none for `other`: its subject is the call's title).
    internal var word: String {
        switch self {
        case .read: "Read"
        case .edit: "Edit"
        case .run: "Run"
        case .search: "Search"
        case .fetch: "Fetch"
        case .tool: "Tool"
        case .other: ""
        }
    }

    internal var symbol: String {
        switch self {
        case .read: "doc.text"
        case .edit: "pencil"
        case .run: "terminal"
        case .search: "magnifyingglass"
        case .fetch: "globe"
        case .tool: "puzzlepiece.extension"
        case .other: "sparkle"
        }
    }
}
