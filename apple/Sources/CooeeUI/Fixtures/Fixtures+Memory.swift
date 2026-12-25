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

    public func deleteMemory(personaId: String, noteId: String) async throws {
        store.with { $0.notes[personaId]?.removeAll { $0.id == noteId } }
    }

    public func clearMemory(personaId: String) async throws { store.with { $0.notes[personaId] = [] } }
}

extension Fixtures {
    public static func sampleNotes() -> [String: [MemoryNote]] {
        [
            "analyst": [
                MemoryNote(id: "n-1", text: "Always compare deck revenue tables against GAAP 10-Q figures.", by: "owner", at: ago(1440)),
                MemoryNote(id: "n-2", text: "Kestrel fiscal year ends 31 Dec.", by: "analyst", at: ago(720)),
            ],
            "chief": [
                MemoryNote(id: "n-3", text: "Prefer concise bulleted morning summaries before 08:30.", by: "owner", at: ago(2880)),
            ],
        ]
    }
}
