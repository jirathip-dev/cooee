// One search per paired window. Never publish results from an earlier query or connection.
import CooeeFFI
import Foundation
import Observation

protocol SearchService: AnyObject, Sendable {
    func searchMessages(query: String, thread: String?) async throws -> [MessageHit]
    func messageContext(thread: String, item: UInt64) async throws -> [HistoryLine]
}

extension CooeeClient: SearchService {}

struct SearchPull {
    private var triggered = false

    mutating func update(offset: CGFloat, visible: Bool, empty: Bool, dragging: Bool) -> Bool? {
        guard dragging else { triggered = false; return nil }
        guard !triggered else { return nil }
        if !visible && offset < -28 { triggered = true; return true }
        if visible && empty && offset > 18 { triggered = true; return false }
        return nil
    }
}

@MainActor @Observable
final class HomeSearch {
    enum Phase: Equatable { case idle, finding, results, offline, failed, shorter }
    private(set) var visible = false
    private(set) var focusRequest = 0
    /// The field opens with the keyboard: from its button, not from a pull.
    private(set) var typesFirst = false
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
    @ObservationIgnored private var drafts: [String: (String, [Attachment])] = [:]

    var words: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    func reveal(in thread: String? = nil, focus: Bool = false) {
        typesFirst = focus
        if scope != thread || visit != nil { reset("") }
        scope = thread
        visible = true
        visit = nil
        if focus { focusRequest &+= 1 }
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

    func disconnect() {
        dismiss()
        drafts.removeAll()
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

    /// Retain unsent text and files when opening another conversation from a search.
    func showLatest(_ row: SessionRow, in app: AppModel) {
        guard app.sessions.rows.contains(where: { $0.id == row.id }) else { dismiss(); return }
        if app.chat?.id != row.id {
            if let chat = app.chat, !chat.draft.isEmpty || !chat.attached.isEmpty {
                drafts[chat.id] = (chat.draft, chat.attached)
            }
            app.open(row)
        }
        restoreDraft(app.chat)
        dismiss()
    }

    func restoreDraft(_ chat: ChatModel?) {
        guard let chat, chat.draft.isEmpty, chat.attached.isEmpty,
            let draft = drafts.removeValue(forKey: chat.id) else { return }
        chat.draft = draft.0
        chat.attached = draft.1
    }
}
