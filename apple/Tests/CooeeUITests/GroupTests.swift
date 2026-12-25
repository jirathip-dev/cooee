import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

private let seats = [Fixtures.chief, Fixtures.planner, Fixtures.manager].map(Fixtures.seated)

@MainActor private func group(_ service: ChatService? = nil) -> ChatModel {
    let chat = ChatModel(id: "room", title: "Friday trip", persona: nil, service: service)
    chat.seats = seats
    return chat
}

private func turn(_ state: String) -> StreamEvent {
    .state(turn: TurnState(text: "", state: state, note: nil, context: nil, capabilities: nil, effort: nil, policy: nil))
}

private func ask(_ folded: Folded? = nil) -> StreamEvent {
    .roomAsk(ask: RoomAskEvent(member: "planner", session: "s2", item: Fixtures.card(3, Fixtures.choice("Which?", ["A", "B"]), folded: folded)))
}

/// Who is named over a run, and what follows it.
@MainActor private func shape(_ chat: ChatModel) -> [String] {
    chat.rows.compactMap { row in
        switch row {
        case .speaker(_, let seat): seat.name
        case .reply(_, let parts): "says \(parts.count)"
        case .you: "you"
        case .ask(let ask): ask.answered ? "answered" : "asks"
        case .note(_, let text): text
        default: nil
        }
    }
}

@MainActor @Test func aBotIsNamedOnceOverEachRunOfItsReplies() {
    let chat = group()
    var asked = Fixtures.item(1, .you(text: "Hi", files: [], voice: false))
    asked.speaker = "owner"
    let items = [
        asked, Fixtures.said(2, Fixtures.chief, "One"), Fixtures.said(3, Fixtures.chief, "Two"),
        Fixtures.said(4, Fixtures.planner, "Three"), Fixtures.item(5, .note(text: "They stopped")),
        Fixtures.said(6, Fixtures.planner, "Four"),
    ]
    for item in items { chat.apply(.item(item: item)) }
    #expect(shape(chat) == ["you", "Chief", "says 2", "Planner", "says 1", "They stopped", "Planner", "says 1"])
    #expect(Set(chat.rows.map(\.id)).count == chat.rows.count)
}

@MainActor @Test func aBotsCardSitsUnderItsNameAndFoldsUntilItSpeaks() {
    let chat = group()
    chat.apply(.roomTurn(turn: RoomTurn(member: "planner", reason: .round, doing: "")))
    chat.apply(ask())
    chat.apply(turn("blocked"))
    #expect(shape(chat) == ["Planner", "asks"])
    chat.apply(ask(Folded(text: "You picked A", ending: .done)))
    #expect(shape(chat) == ["Planner", "answered"])
    chat.apply(.item(item: Fixtures.said(1, Fixtures.planner, "A it is")))
    #expect(shape(chat) == ["Planner", "says 1"])
    chat.apply(ask())
    chat.apply(.roomStop(reason: "stop"))
    #expect(chat.asks.isEmpty && chat.taking == nil)
}

@MainActor @Test func theLineOverTheFieldSaysWhatTheBotDoes() {
    let taking = { RoomTurn(member: "planner", reason: .round, doing: $0) }
    #expect(GroupActivity.words(taking(""), name: "Planner", waits: false) == "Planner is replying…")
    #expect(GroupActivity.words(taking("Reading notes.md"), name: "Planner", waits: false) == "Planner · Reading notes.md")
    #expect(GroupActivity.words(taking("Reading notes.md"), name: "Planner", waits: true) == "Waiting for you")
}

@MainActor @Test func pickingABotFillsInItsName() {
    let names = { Mention.matches($0, in: seats).map(\.name) }
    #expect(names("Make it shorter @") == ["Chief", "Planner", "Account Manager"])
    #expect(names("@pl") == ["Planner"])
    #expect(names("@account") == ["Account Manager"])
    #expect(names("@planner").isEmpty, "a full name needs no picking")
    #expect(names("me@home").isEmpty && names("@Planner make").isEmpty && names("hello").isEmpty)
    let chat = group()
    chat.draft = "Ask @acc"
    chat.naming(seats[2])
    #expect(chat.draft == "Ask @AccountManager ")
}

@Test func namesOfBotsHereAreBold() {
    let text = AttributedString("Hi 👋🏽 @planner and @nobody").naming(seats)
    let bold = text.runs.filter { $0.inlinePresentationIntent == .stronglyEmphasized }.map { String(text[$0.range].characters) }
    #expect(bold == ["@planner"])
    #expect(String(text.characters) == "Hi 👋🏽 @planner and @nobody")
}

@MainActor @Test func theBotWithTheTurnIsAlwaysOverTheChat() {
    let four = seats + [Fixtures.seated(Fixtures.analyst)]
    let shown = { GroupPortraits.shown($0, taking: $1).map(\.id) }
    #expect(shown(four, nil) == ["planner", "chief", "manager"])
    #expect(shown(four, "analyst") == ["planner", "chief", "analyst"])
    #expect(shown(Array(four.prefix(2)), nil) == ["chief", "planner"])
}

@Test func draggingABotMovesItOnceItIsHalfOverTheNext() {
    var order = SeatOrder()
    order.show(seats)
    order.drag("chief", by: 20)
    #expect(order.seats.map(\.id) == ["chief", "planner", "manager"] && order.offset == 20)
    order.drag("chief", by: 40)
    #expect(order.seats.map(\.id) == ["planner", "chief", "manager"] && order.offset == -20)
    order.show(seats)
    #expect(order.seats[0].id == "planner", "news from the server waits for the finger")
    order.drag("chief", by: 900)
    #expect(order.drop() == 2)
    order.drag("chief", by: -10)
    #expect(order.drop() == nil)
}

@MainActor @Test func aGroupIsMadeRenamedReorderedAndMuted() async throws {
    let app = AppModel(service: FixtureService())
    await app.refresh()
    #expect(await app.createGroup(" ", ["chief", "planner"], key: "k1") == nil)
    app.openPendingChat()
    let chat = try #require(app.chat)
    #expect(chat.title == "Chief, Planner" && chat.isGroup && chat.hasPanel)
    #expect(await app.seat("analyst", in: chat) == nil)
    #expect(await app.seat("planner", at: 0, in: chat) == nil)
    #expect(chat.seats.map(\.id) == ["planner", "chief", "analyst"])
    #expect(await app.unseat("chief", from: chat) == nil)
    #expect(chat.seats.map(\.id) == ["planner", "analyst"])
    let row = try #require(app.sessions.rows.first { $0.id == chat.id })
    await app.move(row, .rename(name: "Ferry"))
    await app.move(row, .mute(on: true))
    #expect(chat.title == "Ferry" && app.sessions.rows.first?.about.muted == true)
}
