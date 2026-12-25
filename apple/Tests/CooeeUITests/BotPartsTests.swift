// The parts of the bot panel that keep their own state: memory and routines.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

extension FakeService: MemoryService, RoutineService {
    func addMemory(personaId: String, text: String) async throws -> MemoryNote? { throw Refused() }
    func editMemory(personaId: String, noteId: String, text: String) async throws -> MemoryNote? { throw Refused() }
    func deleteMemory(personaId: String, noteId: String) async throws { throw Refused() }
    func clearMemory(personaId: String) async throws { throw Refused() }
    func setRoutinePaused(id: String, paused: Bool) async throws { throw Refused() }
    func deleteRoutine(id: String) async throws { throw Refused() }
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
    let row = RoutineItem(id: "r", name: "Digest", when: "Mon 09:00", on: true, url: nil, next: nil)
    routines.rows = [row]
    await routines.toggle(row)
    await routines.delete(row)
    #expect(routines.rows == [row] && routines.problem == "No room for it")
}

@MainActor @Test func aFreshPanelReachesMemoryAndRoutines() async {
    let model = PersonaPanelModel(personaId: "analyst", service: FixtureService())
    await model.load()
    guard let row = model.routines.rows.first else { return #expect(Bool(false)) }
    await model.routines.toggle(row)
    #expect(model.routines.rows.first?.on == !row.on)
    #expect(model.memory.notes.count == 2)
}
