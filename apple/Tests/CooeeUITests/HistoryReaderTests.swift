import CooeeFFI
import Testing

@testable import CooeeUI

private let utc = DeviceClock(nowMs: 1_800_000_000_000, offsetMin: 0)

private func line(_ id: UInt64, _ who: String, _ text: String) -> HistoryLine {
    HistoryLine(id: id, who: who, text: text, at: 1_800_000_000_000)
}

private func shown(_ lines: [HistoryLine]) -> [ChatRow] {
    Timeline.rows(lines, clock: utc) { $0 == "p2" ? Seated(Fixtures.analyst) : nil }.filter { if case .day = $0 { false } else { true } }
}

@Test func oldMessagesReadAsTheirChatDoes() {
    let rows = shown([line(1, "owner", "Which ferry?"), line(2, "reply", "The fast one."), line(3, "reply", "It leaves at 9:20.")])
    #expect(rows.count == 2)
    guard case .you(_, let text, _) = rows[0], case .reply(_, let parts) = rows[1] else { return #expect(Bool(false)) }
    #expect(text == "Which ferry?")
    #expect(parts.map(\.id) == ["a2-0", "a3-0"])
    #expect(parts.allSatisfy { $0.mark == nil })
}

@Test func aGroupSaysWhoSpoke() {
    let rows = shown([line(1, "owner", "Hello"), line(2, "p2", "Hi"), line(3, "p2", "All set"), line(4, "p3", "Same")])
    let names = rows.compactMap { if case .speaker(_, let seat) = $0 { seat.name } else { nil } }
    #expect(names == ["Analyst", "p3"])
}

@Test func theRingIsOnTheBubbleWithTheWords() {
    let rows = shown([line(12, "reply", "Earlier"), line(1, "reply", "First part.\n\n```\ncode\n```\n\nThe **ferry** leaves."), line(2, "owner", "ok")])
    guard case .reply(_, let parts) = rows[0] else { return #expect(Bool(false)) }
    let ferry = Found(item: 1, words: ["Ferry"]).part(in: parts)
    #expect(ferry == parts.last?.id && ferry?.hasPrefix("a1-") == true)
    #expect(Found(item: 1, words: ["nowhere"]).part(in: parts) == "a1-0")
    #expect(Found(item: 1, words: ["ferry"]).place(in: rows) == ferry)
    #expect(Found(item: 2, words: ["ok"]).place(in: rows) == rows[1].id)
    #expect(Found(item: 9, words: []).place(in: rows) == nil)
}

@MainActor @Test func theDemoChatsCanBeSearched() async throws {
    let search = HomeSearch()
    search.reveal(focus: true)
    search.edit("ferry")
    await search.find(using: FixtureService(), offline: false, delay: .zero)
    #expect(search.phase == .results)
    let hit = try #require(search.hits.first)
    #expect(hit.parts.contains(SearchPart(text: "ferry", marked: true)))
    let lines = try await FixtureService().messageContext(thread: hit.thread, item: hit.item)
    #expect(lines.contains { $0.id == hit.item })
}

@MainActor @Test func fastTypingSearchesForTheLastWord() async {
    let app = AppModel(service: FixtureService())
    app.search.reveal(focus: true)
    for text in ["f", "fe", "fer", "ferr", "ferry"] { app.search.edit(text) }
    await app.search.running?.value
    #expect(app.search.phase == .results)
    #expect(app.search.hits.isEmpty == false)
}
