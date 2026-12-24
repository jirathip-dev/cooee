import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

private actor DelayedLookup: SearchService {
    private var waiting: [String: CheckedContinuation<[MessageHit], Error>] = [:]
    private var arrivals: [String: CheckedContinuation<Void, Never>] = [:]

    func searchMessages(query: String, thread: String?) async throws -> [MessageHit] {
        try await withCheckedThrowingContinuation { c in
            waiting[query] = c
            arrivals.removeValue(forKey: query)?.resume()
        }
    }

    func started(_ query: String) async {
        if waiting[query] != nil { return }
        await withCheckedContinuation { arrivals[query] = $0 }
    }

    func finish(_ query: String, id: UInt64? = nil) {
        let request = waiting.removeValue(forKey: query)
        if let id {
            request?.resume(returning: [MessageHit(thread: "trip", item: id, at: id, who: "reply",
                parts: [SearchPart(text: query, marked: true)])])
        } else {
            request?.resume(throwing: URLError(.timedOut))
        }
    }

    func messageContext(thread: String, item: UInt64) async throws -> [HistoryLine] { [] }
}

@Test func searchPullRequiresAPersonAndOneDirectionPerGesture() {
    var pull = SearchPull()
    let rubberBand = pull.update(offset: -33, visible: false, empty: true, dragging: false)
    let slight = pull.update(offset: -8, visible: false, empty: true, dragging: true)
    let reveal = pull.update(offset: -30, visible: false, empty: true, dragging: true)
    let bounce = pull.update(offset: 80, visible: true, empty: true, dragging: true)
    #expect(rubberBand == nil && slight == nil)
    #expect(reveal == true && bounce == nil)
    _ = pull.update(offset: 0, visible: true, empty: true, dragging: false)
    let results = pull.update(offset: 60, visible: true, empty: false, dragging: true)
    let hide = pull.update(offset: 60, visible: true, empty: true, dragging: true)
    #expect(results == nil && hide == false)
}

@Test @MainActor func lateSearchAndDisconnectCannotReplaceTheCurrentResults() async throws {
    let state = HomeSearch()
    let service = DelayedLookup()
    state.reveal()
    #expect(state.focusRequest == 0)
    state.edit("first")
    let first = Task { await state.find(using: service, offline: false, delay: .zero) }
    await service.started("first")
    state.edit("second")
    let second = Task { await state.find(using: service, offline: false, delay: .zero) }
    await service.started("second")
    await service.finish("second", id: 9)
    await second.value
    await service.finish("first", id: 1)
    await first.value
    let hit = try #require(state.hits.first)
    #expect(hit.item == 9)
    state.select(hit)
    state.edit("second") // A text field can echo its value as the keyboard resigns.
    #expect(state.visit?.item == 9)
    #expect(state.phase == .results && state.hits == [hit])
    state.back()
    #expect(state.phase == .results && state.hits == [hit])
    state.edit("private")
    let last = Task { await state.find(using: service, offline: false, delay: .zero) }
    await service.started("private")
    state.disconnect()
    await service.finish("private", id: 12)
    await last.value
    #expect(!state.visible && state.query.isEmpty && state.hits.isEmpty && state.visit == nil)
}

@Test @MainActor func scopedLookupErrorsAreRetryableAndNeverShowPriorSnippets() async {
    let state = HomeSearch()
    let service = DelayedLookup()
    state.reveal(in: "trip", focus: true)
    #expect(state.focusRequest == 1 && state.scope == "trip")
    state.edit("    ")
    await state.find(using: nil, offline: false, delay: .zero)
    #expect(state.phase == .idle)
    state.edit("ferry")
    await state.find(using: service, offline: true, delay: .zero)
    #expect(state.phase == .offline)
    state.retry()
    let request = Task { await state.find(using: service, offline: false, delay: .zero) }
    await service.started("ferry")
    await service.finish("ferry")
    await request.value
    #expect(state.phase == .failed && state.hits.isEmpty)
    state.edit(String(repeating: "🦜", count: 1025))
    await state.find(using: service, offline: false, delay: .zero)
    #expect(state.phase == .shorter)
}

@Test @MainActor func searchKeepsTheComposerWithItsOriginalChat() async throws {
    let app = AppModel(service: FixtureService())
    await app.refresh()
    let a = try #require(app.sessions.rows.first)
    let b = try #require(app.sessions.rows.dropFirst().first)
    app.open(a)
    app.chat?.draft = "keep this here"
    app.chat?.attached = [Attachment(name: "ticket.txt", data: Data([7]))]
    app.search.reveal()
    app.search.edit(a.title)
    #expect(app.search.matchingNames(app.sessions.rows).contains { $0.id == a.id })
    app.search.showLatest(b, in: app)
    #expect(app.chat?.id == b.id && app.chat?.draft.isEmpty == true)
    app.search.showLatest(a, in: app)
    #expect(app.chat?.draft == "keep this here")
    #expect(app.chat?.attached.first?.name == "ticket.txt")
    app.search.showLatest(b, in: app)
    app.search.edit("private")
    app.unpair()
    #expect(app.search.query.isEmpty && !app.search.visible)
    app.open(a)
    app.search.restoreDraft(app.chat)
    #expect(app.chat?.draft.isEmpty == true)
}
