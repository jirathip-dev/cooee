// The routine sheet: making, changing and deleting one, and what it says when a value or a call is wrong.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

@MainActor private func panel(_ bot: String) async -> PersonaPanelModel {
    let model = PersonaPanelModel(personaId: bot, threadId: "t-\(bot)", service: FixtureService())
    await model.load()
    return model
}

@MainActor private func morning(_ service: RoutineService = FixtureService()) -> RoutineEditor {
    RoutineEditor(
        sheet: Fixtures.sampleRoutineSheets()["rt-3"]!, thread: nil, bot: "Chief", service: service, changed: { _ in })
}

@MainActor @Test func aNewRoutineIsMadeInItsChatAndListed() async throws {
    let model = await panel("chief")
    await model.routines.add(thread: "t-chief", bot: "Chief")
    let new = try #require(model.routines.open)
    #expect(new.isNew && new.sheet.next == "new routine")
    await new.save()
    #expect(new.fault(.name) != nil && new.fault(.prompt) == "Say what to do.")
    #expect(model.routines.open != nil)
    new.draft.name = "Tea"
    new.draft.prompt = "Remind me to drink tea."
    #expect(new.fault(.name) == nil && new.fault(.prompt) == nil)
    await new.save()
    #expect(model.routines.open == nil)
    #expect(model.routines.rows.last?.name == "Tea")
}

@MainActor @Test func anEditedRoutineShowsItsNewTimeAndADeletedOneIsGone() async throws {
    let model = await panel("chief")
    let row = try #require(model.routines.rows.first)
    await model.routines.edit(row, bot: "Chief")
    let open = try #require(model.routines.open)
    #expect(open.sheet.runs.map(\.failed) == [false, true])
    open.draft.time = "8:15"
    open.on = false
    await open.save()
    #expect(model.routines.open == nil)
    #expect(model.routines.rows.first?.when == "Every day at 8:15" && model.routines.rows.first?.on == false)
    await model.routines.edit(row, bot: "Chief")
    await model.routines.open?.delete()
    #expect(model.routines.open == nil && !model.routines.rows.contains { $0.id == row.id })
}

@MainActor @Test func aRefusedSaveOrDeleteSaysWhyAndKeepsWhatWasTyped() async {
    let routine = morning(FakeService())
    routine.draft.prompt = "Something new"
    await routine.save()
    #expect(routine.fault(nil) == "No room for it." && routine.draft.prompt == "Something new")
    #expect(routine.doing == nil && routine.canSave)
    routine.draft.prompt = "Something else"
    #expect(routine.fault(nil) == nil)
    await routine.delete()
    #expect(routine.fault(nil) == "No room for it.")
    await routine.showKey()
    #expect(routine.key == .failed("No room for it"))
}

@MainActor @Test func aTimeGoneByIsRefusedNextToTheDateField() async {
    let routine = morning(FakeService())
    routine.draft.repeat = .once
    routine.draft.date = "2024-11-10"
    await routine.save()
    #expect(routine.fault(.date) == "Pick a time later than now." && routine.fault(nil) == nil)
    routine.draft.date = "2099-11-10"
    #expect(routine.fault(.date) == nil)
}

@MainActor @Test func aWrongValueIsSaidNextToItsFieldOnlyWhileItIsOnShow() async {
    let routine = morning()
    routine.draft.repeat = .weekly
    routine.toggle(.mon)
    #expect(routine.fault(.days) == nil, "nothing is said before Save")
    await routine.save()
    #expect(routine.fault(.days) == "Pick at least one day.")
    routine.waits = true
    routine.event = .github
    #expect(routine.fault(.days) == nil && routine.fault(.repo) == "Write it like owner/name.")
    routine.waits = false
    routine.toggle(.fri)
    #expect(routine.fault(.days) == nil)
}

@MainActor @Test func aNewWebhookStaysOpenWithItsAddressAndHidesItsKey() async throws {
    let model = await panel("chief")
    await model.routines.edit(try #require(model.routines.rows.first), bot: "Chief")
    let open = try #require(model.routines.open)
    open.waits = true
    #expect(open.event == .webhook && open.address == nil)
    await open.save()
    #expect(model.routines.open != nil && open.address == "https://mac.example/hooks/in/rt-3")
    #expect(open.key == .hidden)
    await open.showKey()
    #expect(open.key == .shown("5f1c9a7be2d04836"))
}

@MainActor @Test func nothingCanBeWaitedForUntilTheMacCanBeReached() async {
    var sheet = Fixtures.sampleRoutineSheets()["rt-3"]!
    sheet.offers = []
    let routine = RoutineEditor(sheet: sheet, thread: nil, bot: "Chief", service: FixtureService(), changed: { _ in })
    #expect(!routine.repeats.contains(.custom) && routine.canSave)
    routine.waits = true
    #expect(routine.events.isEmpty && !routine.canSave)
}
