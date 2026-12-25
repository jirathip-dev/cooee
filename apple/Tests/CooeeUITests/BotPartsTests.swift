// The parts of the bot panel that keep their own state: memory and routines.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

/// The server's refusal, as the Rust client throws it.
private let routineRefused = FfiError.Http(status: 400, text: "No room for it")

extension FakeService: MemoryService, RoutineService {
    func addMemory(personaId: String, text: String) async throws -> MemoryNote? { throw Refused() }
    func editMemory(personaId: String, noteId: String, text: String) async throws -> MemoryNote? { throw Refused() }
    func deleteMemory(personaId: String, noteId: String) async throws { throw Refused() }
    func clearMemory(personaId: String) async throws { throw Refused() }
    func setRoutinePaused(id: String, paused: Bool) async throws { throw routineRefused }
    func deleteRoutine(id: String) async throws { throw routineRefused }
    func newRoutine(thread: String) async throws -> RoutineSheet { throw routineRefused }
    func createRoutine(thread: String, draft: RoutineDraft) async throws -> RoutineSheet { throw routineRefused }
    func routine(id: String) async throws -> RoutineSheet { throw routineRefused }
    func saveRoutine(id: String, draft: RoutineDraft, on: Bool) async throws -> RoutineSheet {
        guard draft.repeat == .once else { throw routineRefused }
        throw FfiError.Http(status: 400, text: "BAD_DATE: Pick a time later than now.")
    }
    func routineKey(id: String) async throws -> String { throw routineRefused }
}

private struct Refused: LocalizedError {
    var errorDescription: String? { "No room for it" }
}

@MainActor @Test func aRefusedNoteSaysWhyAndChangesNothing() async {
    let memory = MemoryModel(personaId: "analyst", service: FakeService())
    let note = MemoryNote(id: "n", text: "Year ends in June", by: "owner", at: 0)
    memory.notes = [note]
    for change in [
        { await memory.add("Year ends in May") },
        { await memory.edit(note, to: "Year ends in May") },
        { await memory.delete(note) },
        { await memory.clear() },
    ] {
        memory.problem = nil
        #expect(await !change())
        #expect(memory.notes == [note] && memory.problem == "No room for it" && !memory.busy)
    }
}

@MainActor @Test func aNoteIsAddedEditedAndForgottenInPlace() async {
    let memory = MemoryModel(personaId: "chief", service: FixtureService())
    memory.notes = Fixtures.sampleNotes()["chief"] ?? []
    #expect(memory.count == "4 notes")
    #expect(await memory.add("  Lives in Hobart \n"))
    #expect(memory.notes.first?.text == "Lives in Hobart")
    let old = memory.notes[1]
    #expect(!memory.canSave(" \n") && !memory.canSave(old.text, over: old))
    #expect(await memory.edit(old, to: "Prefers aisle seats"))
    #expect(memory.notes[1].id == old.id && memory.notes[1].text == "Prefers aisle seats")
    #expect(noteOrigin(note: old, bot: "Chief", clock: .now).hasPrefix("From a chat "))
    #expect(noteOrigin(note: memory.notes[1], bot: "Chief", clock: .now) == "You told Chief")
    #expect(await memory.delete(memory.notes[1]))
    #expect(memory.count == "4 notes")
    #expect(await memory.clear())
    #expect(memory.count == "Nothing yet")
}

@MainActor @Test func aRefusedRoutineChangeKeepsTheRow() async {
    let routines = RoutinesModel(service: FakeService())
    let row = RoutineItem(id: "r", name: "Digest", when: "Mon 09:00", on: true, url: nil, next: nil, opens: true)
    routines.rows = [row]
    await routines.toggle(row)
    #expect(routines.rows == [row] && routines.problem == "No room for it")
    routines.problem = nil
    await routines.edit(row, bot: "Chief")
    #expect(routines.open == nil && routines.problem == "No room for it")
}

@MainActor @Test func aFreshPanelReachesMemoryAndRoutines() async {
    let model = PersonaPanelModel(personaId: "analyst", service: FixtureService())
    await model.load()
    guard let row = model.routines.rows.first else { return #expect(Bool(false)) }
    await model.routines.toggle(row)
    #expect(model.routines.rows.first?.on == !row.on)
    #expect(model.memory.notes.count == 2)
}
