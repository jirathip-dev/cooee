// When the phone taps back, and that opening a chat never does.
import CooeeFFI
import Testing

@testable import CooeeUI

private func turn(_ state: String) -> TurnState {
    var turn = TurnState.idle
    turn.state = state
    return turn
}

@MainActor private func chat(_ service: FakeService = FakeService()) -> ChatModel {
    ChatModel(id: "t-planner", title: "Planner", persona: Fixtures.planner, service: service)
}

@MainActor @Test func aTurnTapsWhenItEndsOrNeedsTheOwner() async {
    let chat = chat()
    await chat.open()
    #expect(chat.felt == nil, "a chat opens quietly")
    chat.apply(.state(turn: turn("working")))
    #expect(chat.felt == nil)
    chat.apply(.state(turn: turn("blocked")))
    #expect(chat.felt?.feel == .needsYou)
    chat.apply(.state(turn: turn("blocked")))
    #expect(chat.felt?.count == 1, "the same wait taps once")
    chat.apply(.state(turn: turn("working")))
    chat.apply(.state(turn: turn("done")))
    #expect(chat.felt?.feel == .replied && chat.felt?.count == 2)
    chat.apply(.state(turn: turn("working")))
    chat.apply(.state(turn: turn("error")))
    #expect(chat.felt?.feel == .failed)
}

@MainActor @Test func aStoppedTurnTapsOnce() async {
    let chat = chat()
    chat.apply(.state(turn: turn("working")))
    await chat.stop()
    chat.apply(.state(turn: turn("done")))
    #expect(chat.felt == Felt(feel: .stopped, count: 1))
}

@MainActor @Test func theOwnersMovesTap() async {
    let service = FakeService()
    let chat = chat(service)
    chat.draft = "hi"
    await chat.submit()
    #expect(chat.felt == Felt(feel: .sent, count: 1))
    await chat.answer(1, Fixtures.option("deny", "Deny", "reject_once"), title: "")
    #expect(chat.felt?.feel == .picked)
    await chat.answer(1, Fixtures.option("allow", "Allow once", "allow_once"), title: "")
    #expect(chat.felt?.feel == .approved)
    service.fails = true
    chat.draft = "again"
    await chat.submit()
    #expect(chat.felt?.feel == .failed && !chat.kept.isEmpty)
}

@MainActor @Test func droppedFilesGoWithTheNextMessage() async {
    let service = FakeService()
    let chat = chat(service)
    chat.attach([Attachment(name: "a.pdf", data: .init([1])), Attachment(name: "b.png", data: .init([2]))])
    await chat.submit()
    #expect(service.sentRecords.first?.files.map(\.name) == ["a.pdf", "b.png"])
}
