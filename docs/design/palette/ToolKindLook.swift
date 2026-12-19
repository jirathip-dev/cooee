import CooeeCore

extension ToolKind {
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
