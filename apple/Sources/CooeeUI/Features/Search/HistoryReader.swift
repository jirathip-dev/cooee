// A message hit opens a separate slice. Only “Jump to latest” opens the live tail and marks it read.
import CooeeFFI
import SwiftUI

/// The message a search opened, and the words it found there.
struct Found: Equatable {
    let item: UInt64
    let words: [String]

    /// The bubble with the words in it, or the message's first.
    func part(in parts: [ReplyPart]) -> String? {
        let own = parts.filter { $0.id.hasPrefix("a\(item)-") }
        let said = own.first { part in
            let text = part.blocks.map(\.words).joined(separator: " ")
            return words.contains { text.localizedCaseInsensitiveContains($0) }
        }
        return (said ?? own.first)?.id
    }

    /// What to scroll to: the bubble, as neighbouring replies share one row.
    func place(in rows: [ChatRow]) -> String? {
        for row in rows {
            switch row {
            case .you(let mark, _, _) where mark.item == item: return row.id
            case .reply(_, let parts): if let part = part(in: parts) { return part }
            default: continue
            }
        }
        return nil
    }
}

struct HistoryReader: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    let app: AppModel
    let hit: MessageHit
    @State private var lines: [HistoryLine] = []
    @State private var failed = false
    @State private var attempt = 0

    var body: some View {
        VStack(spacing: 8) {
            if let row = app.sessions.rows.first(where: { $0.id == hit.thread }) {
                header(row)
                if failed {
                    VStack(spacing: 12) {
                        Text("Couldn’t open this message").foregroundStyle(look.palette.mute)
                        Button("Retry") { attempt += 1 }.buttonStyle(.bordered)
                    }.frame(maxHeight: .infinity)
                } else if lines.isEmpty {
                    Text("Loading messages…").foregroundStyle(look.palette.mute).frame(maxHeight: .infinity)
                } else {
                    conversation(row)
                }
                Button { app.search.showLatest(row, in: app) } label: {
                    Image(systemName: "arrow.down").roundGlass(look, size: 40)
                        .frame(width: 44, height: 44).contentShape(.circle)
                }
                .buttonStyle(.plain).accessibilityLabel("Jump to latest").padding(.vertical, 8)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .foregroundStyle(look.palette.foreground)
        .background(look.palette.background.ignoresSafeArea())
        .task(id: attempt) { await load() }
        .accessibilityAction(.escape) { app.search.back() }
    }

    private func header(_ row: SessionRow) -> some View {
        ZStack(alignment: .topLeading) {
            VStack(spacing: -10) {
                let height: CGFloat = width == .compact ? 62 : 56
                if row.members.isEmpty {
                    PortraitView(bird: row.bird, height: height, interactive: true)
                } else {
                    GroupPortraits(seats: row.members, height: height)
                }
                Text(row.title).lineLimit(1).ui(width == .compact ? 15 : 14, .semibold, look)
                    .padding(.horizontal, 14).padding(.vertical, 7)
                    .surface(look, radius: 22).frame(minHeight: 44)
            }.padding(.horizontal, 54).frame(maxWidth: .infinity)
            Button { app.search.back() } label: {
                Image(systemName: "chevron.left").font(.system(size: 17, weight: .semibold)).roundGlass(look, size: 44)
            }.buttonStyle(.plain).accessibilityLabel("Back to results").padding(.top, 10)
        }.padding(.horizontal, 16).padding(.vertical, 8)
    }

    private func conversation(_ row: SessionRow) -> some View {
        let rows = Timeline.rows(lines) { who in app.sessions.personas.first { $0.id == who }.map(Seated.init) }
        let found = Found(item: hit.item, words: hit.parts.filter(\.marked).map(\.text))
        return ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    ForEach(rows) { old($0, found) }
                }
                .environment(\.bubble, row.members.isEmpty ? row.bird.bubble(look) : look.palette.raised)
                .environment(\.named, row.members)
                .frame(maxWidth: 760).frame(maxWidth: .infinity)
                .padding(.horizontal, 16)
            }
            .task(id: hit.item) {
                await Task.yield()
                guard !Task.isCancelled else { return }
                proxy.scrollTo(found.place(in: rows), anchor: .center)
            }
        }
    }

    /// Reading only: an old message takes no reaction and an old card no answer.
    @ViewBuilder private func old(_ row: ChatRow, _ found: Found) -> some View {
        switch row {
        case .you(let mark, let text, let files): YouBubble(text: text, files: files, found: mark.item == found.item)
        case .reply(_, let parts): ReplyBubbles(parts: parts, found: found.part(in: parts))
        case .speaker(_, let seat): SpeakerRow(seat: seat)
        case .day(_, let text), .note(_, let text): NoteRow(text: text)
        case .tools, .card, .ask, .folded, .failed: EmptyView()
        }
    }

    private func load() async {
        guard let service = app.service as? SearchService else { failed = true; return }
        failed = false
        do {
            let result = try await service.messageContext(thread: hit.thread, item: hit.item)
            guard !Task.isCancelled, app.service === service, app.search.visit == hit else { return }
            if result.contains(where: { $0.id == hit.item }) { lines = result } else { failed = true }
        } catch {
            guard !Task.isCancelled, app.service === service, app.search.visit == hit else { return }
            failed = true
        }
    }
}
