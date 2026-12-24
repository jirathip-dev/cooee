// A message hit opens a separate slice. Only “Jump to latest” opens the live tail and marks it read.
import CooeeFFI
import SwiftUI

struct HistoryReader: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.accessibilityReduceMotion) private var reduced
    let app: AppModel
    let hit: MessageHit
    @State private var lines: [HistoryLine] = []
    @State private var failed = false
    @State private var highlight = true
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
            VStack(spacing: 0) {
                BirdView(bird: row.bird, mood: .idle, size: width == .compact ? 124 : 96)
                Text(row.title).ui(15, .medium, look).lineLimit(1)
                Text("Search result").ui(12, .regular, look).foregroundStyle(look.palette.mute)
            }.padding(.horizontal, 52).frame(maxWidth: .infinity)
            Button { app.search.back() } label: {
                Image(systemName: "chevron.left").roundGlass(look, size: 44)
            }.buttonStyle(.plain).accessibilityLabel("Back to results").padding(.top, 10)
        }.padding(.horizontal, 16)
    }

    private func conversation(_ row: SessionRow) -> some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    ForEach(lines, id: \.id) { line in
                        message(line, in: row).id(line.id)
                    }
                }
                .frame(maxWidth: 760).frame(maxWidth: .infinity)
                .padding(.horizontal, 14)
            }
            .task(id: hit.item) {
                await Task.yield()
                guard !Task.isCancelled else { return }
                proxy.scrollTo(hit.item, anchor: .center)
                try? await Task.sleep(for: .milliseconds(1500))
                guard !Task.isCancelled else { return }
                withAnimation(reduced ? nil : .easeOut(duration: 0.24)) { highlight = false }
            }
        }
    }

    private func message(_ line: HistoryLine, in row: SessionRow) -> some View {
        let own = line.who == "owner"
        return VStack(alignment: own ? .trailing : .leading, spacing: 6) {
            Text("\(searchSender(line.who, row: row, in: app.sessions)) · \(Clock.since(line.at))")
                .ui(12, .medium, look).foregroundStyle(look.palette.mute)
            if own {
                YouBubble(text: line.text, files: [])
            } else {
                MarkdownView(text: line.text)
            }
        }
        .padding(9)
        .frame(maxWidth: .infinity, alignment: own ? .trailing : .leading)
        .background(look.palette.foreground.opacity(highlight && line.id == hit.item ? 0.1 : 0),
                    in: .rect(cornerRadius: 16))
        .accessibilityValue(line.id == hit.item ? "Matched message" : "")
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
