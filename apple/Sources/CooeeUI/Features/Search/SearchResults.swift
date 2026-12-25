import CooeeFFI
import SwiftUI

struct SearchResults: View {
    @Environment(\.look) private var look
    let app: AppModel
    let opened: (SessionRow) -> Void
    private var state: HomeSearch { app.search }

    var body: some View {
        let names = state.matchingNames(app.sessions.rows)
        let hits = state.hits.filter { hit in app.sessions.rows.contains { $0.id == hit.thread } }
        Group {
            if !names.isEmpty { heading("Chats") }
            ForEach(names, id: \.id) { row in
                Button {
                    state.showLatest(row, in: app)
                    opened(row)
                } label: { SessionRowView(row: row, named: true) }
                .buttonStyle(.plain)
            }
            if !hits.isEmpty { heading("Messages") }
            ForEach(hits, id: \.thread) { hit in
                if let row = app.sessions.rows.first(where: { $0.id == hit.thread }) {
                    Button { state.select(hit) } label: {
                        SessionRowView(
                            row: row, selected: state.visit == hit,
                            hit: (snippet(hit, row: row), rowTime(at: hit.at, clock: .now)))
                    }
                        .buttonStyle(.plain)
                }
            }
            feedback(empty: names.isEmpty && hits.isEmpty)
        }
    }

    private func heading(_ title: String) -> some View {
        Text(title).ui(13, .medium, look).foregroundStyle(look.palette.mute)
            .padding(.horizontal, 20).padding(.vertical, 8).accessibilityAddTraits(.isHeader)
    }

    private func snippet(_ hit: MessageHit, row: SessionRow) -> AttributedString {
        var text = AttributedString()
        if hit.who != "owner", hit.who != "reply" { text += AttributedString(name(of: hit.who, in: app.sessions) + ": ") }
        for part in hit.parts {
            var segment = AttributedString(part.text)
            if part.marked { segment.foregroundColor = look.palette.foreground }
            if part.marked { segment.inlinePresentationIntent = .stronglyEmphasized }
            text.append(segment)
        }
        return text
    }

    @ViewBuilder private func feedback(empty: Bool) -> some View {
        VStack(spacing: 12) {
            switch state.phase {
            case .idle: EmptyView()
            case .finding: Text("Searching messages…")
            case .results: if empty { Text("No matches") }
            case .shorter: Text("Try a shorter search.")
            case .offline, .failed:
                Text(state.phase == .offline ? "Offline. Messages are unavailable." : "Couldn’t search messages")
                Button("Retry") { state.retry() }.buttonStyle(.bordered)
            }
        }
        .ui(14, .regular, look).foregroundStyle(look.palette.mute)
        .multilineTextAlignment(.center).frame(maxWidth: .infinity).padding(18)
    }
}

/// The bot `who` in a group.
func name(of who: String, in sessions: Sessions) -> String {
    sessions.personas.first { $0.id == who }?.name ?? who
}
