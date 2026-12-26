// One search per paired window. Never publish results from an earlier query or connection.
import CooeeFFI
import Foundation
import Observation

protocol SearchService: AnyObject, Sendable {
    func searchMessages(query: String, thread: String?) async throws -> [MessageHit]
    func messageContext(thread: String, item: UInt64) async throws -> [HistoryLine]
}

extension CooeeClient: SearchService {}

@MainActor @Observable
final class HomeSearch {
    enum Phase: Equatable { case idle, finding, results, offline, failed, shorter }
    private(set) var visible = false
    private(set) var focusRequest = 0
    private(set) var scope: String?
    private(set) var query = ""
    private(set) var phase = Phase.idle
    private(set) var hits: [MessageHit] = []
    private(set) var visit: MessageHit?
    private(set) var revision: UInt64 = 0
    /// Where to look, and whether that is offline. Each edit starts its own search: a view's `task(id:)` can miss
    /// the last of several fast changes.
    @ObservationIgnored var source: (@MainActor () -> (SearchService?, offline: Bool))?
    @ObservationIgnored private(set) var running: Task<Void, Never>?

    var words: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Shows the field with the keyboard, to look in every chat or only in `thread`.
    func reveal(in thread: String? = nil) {
        if scope != thread || visit != nil { reset("") }
        scope = thread
        visible = true
        visit = nil
        focusRequest &+= 1
    }

    func edit(_ text: String) {
        // Losing focus can commit the same string again while opening a hit.
        guard text != query else { return }
        visit = nil
        reset(text)
    }

    private func reset(_ text: String) {
        revision &+= 1
        query = text
        hits = []
        phase = words.isEmpty ? .idle : .finding
        running?.cancel()
        guard let source, phase == .finding else { return }
        running = Task {
            let (service, offline) = source()
            await find(using: service, offline: offline)
        }
    }

    func dismiss() {
        visible = false
        scope = nil
        visit = nil
        reset("")
    }

    /// Puts an empty field away once a finger scrolls the chats up past it.
    func scrolled(to offset: CGFloat, dragging: Bool) {
        if visible, words.isEmpty, dragging, offset > 18 { dismiss() }
    }

    func disconnect() {
        dismiss()
    }

    func matchingNames(_ rows: [SessionRow]) -> [SessionRow] {
        guard !words.isEmpty, scope == nil else { return [] }
        return rows.filter { chatNameMatches(title: $0.title, query: words) }
    }

    func retry() { reset(query) }

    func find(using service: SearchService?, offline: Bool, delay: Duration = .milliseconds(180)) async {
        let current = revision
        let term = words
        guard visible, visit == nil, !term.isEmpty else { return }
        guard phase != .results else { return }
        try? await Task.sleep(for: delay)
        guard !Task.isCancelled, revision == current else { return }
        guard !offline, let service else { phase = .offline; hits = []; return }
        guard term.utf8.count <= 1024, term.split(whereSeparator: \.isWhitespace).count <= 128 else {
            phase = .shorter
            return
        }
        phase = .finding
        do {
            let result = try await service.searchMessages(query: term, thread: scope)
            guard !Task.isCancelled, revision == current, visit == nil else { return }
            hits = result
            phase = .results
        } catch {
            guard !Task.isCancelled, revision == current else { return }
            phase = .failed
            hits = []
        }
    }

    func select(_ hit: MessageHit) {
        guard visible, hits.contains(hit) else { return }
        revision &+= 1
        visit = hit
    }

    func back() {
        visit = nil
        revision &+= 1
    }

    /// Opens `row`'s chat at its end, in place of what was found.
    func showLatest(_ row: SessionRow, in app: AppModel) {
        if app.sessions.rows.contains(where: { $0.id == row.id }) { app.open(row) }
        dismiss()
    }
}
