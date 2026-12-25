// Demo memory.
import CooeeFFI
import Foundation

extension FixtureService: MemoryService {
    public func addMemory(personaId: String, text: String) async throws -> MemoryNote? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        return store.with { s in
            let note = MemoryNote(id: UUID().uuidString, text: trimmed, by: "owner", at: Fixtures.ago(0))
            s.notes[personaId, default: []].insert(note, at: 0)
            return note
        }
    }

    public func editMemory(personaId: String, noteId: String, text: String) async throws -> MemoryNote? {
        store.with { s in
            guard let at = s.notes[personaId]?.firstIndex(where: { $0.id == noteId }) else { return nil }
            let note = MemoryNote(id: noteId, text: text, by: "owner", at: Fixtures.ago(0))
            s.notes[personaId]?[at] = note
            return note
        }
    }

    public func deleteMemory(personaId: String, noteId: String) async throws {
        store.with { $0.notes[personaId]?.removeAll { $0.id == noteId } }
    }

    public func clearMemory(personaId: String) async throws { store.with { $0.notes[personaId] = [] } }
}

extension Fixtures {
    public static func sampleNotes() -> [String: [MemoryNote]] {
        [
            "analyst": [
                MemoryNote(id: "n-2", text: "Kestrel fiscal year ends 31 Dec.", by: "persona", at: ago(720)),
                MemoryNote(id: "n-1", text: "Always compare deck revenue tables against GAAP 10-Q figures.", by: "owner", at: ago(1440)),
            ],
            "chief": [
                MemoryNote(id: "n-6", text: "Prefers window seats", by: "persona", at: ago(3 * 1440)),
                MemoryNote(id: "n-5", text: "Sam is vegetarian", by: "owner", at: ago(4 * 1440)),
                MemoryNote(id: "n-4", text: "No meetings before 9:30", by: "owner", at: ago(5 * 1440)),
                MemoryNote(id: "n-3", text: "Likes short answers", by: "persona", at: ago(9 * 1440)),
            ],
        ]
    }
}
