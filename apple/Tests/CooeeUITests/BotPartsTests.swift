// The parts of the bot panel that keep their own state: memory and routines.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

extension FakeService: MemoryService, RoutineService {
    func addMemory(personaId: String, text: String) async throws -> MemoryNote? { throw Refused() }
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
    #expect(await !memory.add("Year ends in May"))
    #expect(memory.notes == [note] && memory.problem == "No room for it")
    await memory.delete(note)
    await memory.clear()
    #expect(memory.notes == [note])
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
