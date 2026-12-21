// Mac menu bar extra (`docs/design/menu-bar/README.md`): template bird mark (`MenuBarMark`) with corner dot
// cutout while a bot needs you or the hub is unreachable, and compact native-style dropdown panel.
import CooeeFFI
import SwiftUI

/// Snapshot powering `MenuBarIcon` and `MenuBarPanel`.
public struct MenuBarGlance: Sendable, Equatable {
    public let recent: [SessionRow]
    public let needsYou: Bool
    public let unreachable: Bool

    /// Dot cuts into `MenuBarMark` only when a bot needs you (ask/approval) or the hub is unreachable.
    public var showsDot: Bool { needsYou || unreachable }

    public init(recent: [SessionRow] = [], needsYou: Bool = false, unreachable: Bool = false) {
        self.recent = recent
        self.needsYou = needsYou
        self.unreachable = unreachable
    }

    @MainActor
    public init(app: AppModel, limit: Int = 6) {
        let rows = Array(app.sessions.rows.prefix(limit))
        let needs = app.sessions.rows.contains { $0.tone == .needs || $0.mood == .needsYou }
        let offline = app.isPaired && (app.connection != .live || app.problem != nil)
        self.init(recent: rows, needsYou: needs, unreachable: offline)
    }
}

/// Monochrome template menu bar mark (`MenuBarMark`) with a small dot cut into its bottom-trailing corner when `dot`.
public struct MenuBarIcon: View {
    private let mark: Image
    private let dot: Bool

    public init(mark: Image? = nil, dot: Bool) {
        self.mark = mark ?? Self.defaultMark()
        self.dot = dot
    }

    public var body: some View {
        mark.resizable()
            .renderingMode(.template)
            .scaledToFit()
            .frame(width: 18, height: 18)
            .mask {
                ZStack(alignment: .bottomTrailing) {
                    Rectangle()
                    if dot {
                        Circle().frame(width: 9, height: 9).blendMode(.destinationOut)
                    }
                }
                .compositingGroup()
            }
            .overlay(alignment: .bottomTrailing) {
                if dot { Circle().frame(width: 6, height: 6).padding(1.5) }
            }
    }

    public static func defaultMark() -> Image {
        #if os(macOS)
            if let ns = NSImage(named: "MenuBarMark") {
                return Image(nsImage: ns)
            }
        #else
            if let ui = UIImage(named: "MenuBarMark") {
                return Image(uiImage: ui)
            }
        #endif
        return Image(systemName: "bird.fill")
    }
}

/// Compact native-style menu bar dropdown on the neutral Cooee palette.
public struct MenuBarPanel: View {
    public enum Action: Sendable, Equatable {
        case chat(String)
        case quickComposer
        case openMain
        case settings
        case quit
    }

    public static let width: CGFloat = 260

    @Environment(\.look) private var look
    private let glance: MenuBarGlance
    private let shortcutHint: String
    private let onAction: (Action) -> Void

    public init(
        _ glance: MenuBarGlance,
        shortcutHint: String = "⌥Space",
        onAction: @escaping (Action) -> Void = { _ in }
    ) {
        self.glance = glance
        self.shortcutHint = shortcutHint
        self.onAction = onAction
    }

    public var body: some View {
        let palette = look.palette
        VStack(alignment: .leading, spacing: 0) {
            Text("Recent Bots")
                .ui(11, .semibold, look)
                .foregroundStyle(palette.mute)
                .padding(.horizontal, 9)
                .frame(height: 22)

            if glance.recent.isEmpty {
                Text("No chats yet")
                    .ui(13, .regular, look)
                    .foregroundStyle(palette.mute)
                    .padding(.horizontal, 9)
                    .frame(height: 24)
            } else {
                ForEach(glance.recent, id: \.id) { row in
                    MenuBarRow(action: { onAction(.chat(row.id)) }) { hover in
                        RecentBotRow(row: row, hover: hover)
                    }
                }
            }

            MenuBarDivider()
            MenuBarCommand(title: "Quick Composer…", hint: shortcutHint) { onAction(.quickComposer) }
            MenuBarCommand(title: "Open Cooee") { onAction(.openMain) }
            MenuBarCommand(title: "Settings…", hint: "⌘,", key: ",") { onAction(.settings) }
            MenuBarDivider()
            MenuBarCommand(title: "Quit Cooee") { onAction(.quit) }
        }
        .padding(5)
        .frame(width: Self.width)
        .foregroundStyle(palette.foreground)
        .background(palette.card, in: .rect(cornerRadius: 10))
        .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(palette.edge) }
    }
}

private struct MenuBarRow<Label: View>: View {
    @Environment(\.look) private var look
    @State private var hover = false
    let action: () -> Void
    @ViewBuilder let label: (Bool) -> Label

    var body: some View {
        Button(action: action) {
            label(hover)
                .padding(.horizontal, 9)
                .frame(maxWidth: .infinity, minHeight: 24, alignment: .leading)
                .foregroundStyle(hover ? Color.white : look.palette.foreground)
                .background(hover ? look.palette.lead : .clear, in: .rect(cornerRadius: 5))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
    }
}

private struct MenuBarCommand: View {
    @Environment(\.look) private var look
    let title: String
    var hint: String?
    var key: Character?
    let action: () -> Void

    var body: some View {
        MenuBarRow(action: action) { hover in
            HStack {
                Text(title).ui(13, .regular, look)
                Spacer()
                if let hint {
                    Text(hint)
                        .ui(12, .regular, look)
                        .foregroundStyle(hover ? Color.white : look.palette.mute)
                }
            }
        }
        .keyboardShortcut(key.map { KeyboardShortcut(KeyEquivalent($0)) })
    }
}

private struct RecentBotRow: View {
    @Environment(\.look) private var look
    let row: SessionRow
    let hover: Bool

    var body: some View {
        HStack(spacing: 8) {
            BirdView(bird: row.bird, mood: row.mood, size: 20)
                .frame(width: 24, alignment: .leading)
            Text(row.title)
                .ui(13, .regular, look)
                .lineLimit(1)
            Spacer(minLength: 6)
            if let dotColor {
                Circle().fill(hover ? Color.white : dotColor).frame(width: 7, height: 7)
            }
        }
        .frame(height: 26)
    }

    private var dotColor: Color? {
        if row.tone == .working { return look.palette.green }
        if row.tone == .needs { return look.palette.red }
        return row.unseen > 0 ? look.palette.lead : nil
    }
}

private struct MenuBarDivider: View {
    @Environment(\.look) private var look

    var body: some View {
        Rectangle()
            .fill(look.palette.edge)
            .frame(height: 1)
            .padding(.horizontal, 9)
            .padding(.vertical, 5)
    }
}
