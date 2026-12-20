// How the Rust core's tones, tool kinds and tool states look (from `docs/design/palette/ToolKindLook.swift`).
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

    /// Terminal's lowercase kind, padded to one column.
    internal var ascii: String {
        let word = self == .other ? "·" : word.lowercased()
        return word.padding(toLength: 6, withPad: " ", startingAt: 0)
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

    /// Scene's farm sprite for the kind (`assets/sprites/row-<kind>.png`).
    internal var sprite: String {
        switch self {
        case .read, .search, .fetch: "row-read"
        case .edit: "row-edit"
        case .run, .tool, .other: "row-run"
        }
    }
}

extension ToolStatus {
    /// Scene's sprite once a row settles.
    internal var sprite: String? {
        switch self {
        case .running: nil
        case .done: "row-done"
        case .failed: "row-fail"
        }
    }
}
