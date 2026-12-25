// What one bot remembers. The bot panel holds it and fills it when the panel loads.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class MemoryModel {
    public internal(set) var notes: [MemoryNote] = []
    public var problem: String?

    @ObservationIgnored private let service: MemoryService?
    public let personaId: String

    public init(personaId: String, service: MemoryService?) {
        self.personaId = personaId
        self.service = service
    }

    /// Returns false when the note was not saved, so the sheet can keep its text.
    @discardableResult
    public func add(_ text: String) async -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let service, !trimmed.isEmpty else { return false }
        do {
            if let note = try await service.addMemory(personaId: personaId, text: trimmed) {
                notes.insert(note, at: 0)
            }
            problem = nil
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }

    public func delete(_ note: MemoryNote) async {
        guard let service else { return }
        do {
            try await service.deleteMemory(personaId: personaId, noteId: note.id)
            notes.removeAll { $0.id == note.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func clear() async {
        guard let service else { return }
        do {
            try await service.clearMemory(personaId: personaId)
            notes = []
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }
}
