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
        LazyVStack(alignment: .leading, spacing: 0) {
            if !names.isEmpty { heading("Chats") }
            ForEach(names, id: \.id) { row in
                Button {
                    state.showLatest(row, in: app)
                    opened(row)
                } label: { SessionRowView(row: row) }
                .buttonStyle(.plain)
            }
            if !hits.isEmpty { heading("Messages") }
            ForEach(hits, id: \.thread) { hit in
                if let row = app.sessions.rows.first(where: { $0.id == hit.thread }) {
                    Button { state.select(hit) } label: { result(row, hit: hit) }
                        .buttonStyle(.plain)
                }
            }
            feedback(empty: names.isEmpty && hits.isEmpty)
        }
    }

    private func heading(_ title: String) -> some View {
        Text(title).ui(13, .medium, look).foregroundStyle(look.palette.mute)
            .padding(.horizontal, 18).padding(.vertical, 8).accessibilityAddTraits(.isHeader)
    }

    private func result(_ row: SessionRow, hit: MessageHit) -> some View {
        HStack(alignment: .top, spacing: 10) {
            BirdView(bird: row.bird, mood: .idle, size: 42)
            VStack(alignment: .leading, spacing: 5) {
                HStack {
                    Text(row.title).lineLimit(1).ui(16, .medium, look)
                    Spacer(minLength: 4)
                    Text(Clock.since(hit.at)).ui(12, .regular, look).foregroundStyle(look.palette.mute)
                }
                Text(snippet(hit, row: row)).font(.system(size: 14)).lineLimit(3)
                    .multilineTextAlignment(.leading)
            }
        }
        .foregroundStyle(look.palette.foreground)
        .padding(.horizontal, 16).padding(.vertical, 10).contentShape(.rect)
    }

    private func snippet(_ hit: MessageHit, row: SessionRow) -> AttributedString {
        var text = AttributedString(searchSender(hit.who, row: row, in: app.sessions) + " · ")
        text.foregroundColor = look.palette.mute
        for part in hit.parts {
            var segment = AttributedString(part.text)
            segment.foregroundColor = part.marked ? look.palette.foreground : look.palette.mute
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

func searchSender(_ who: String, row: SessionRow, in sessions: Sessions) -> String {
    switch who {
    case "owner": "You"
    case "reply": row.title
    default: sessions.personas.first { $0.id == who }?.name ?? who
    }
}
