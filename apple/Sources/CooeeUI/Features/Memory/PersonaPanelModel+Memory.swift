import CooeeFFI
import Foundation

// The bot panel's memory calls.
extension PersonaPanelModel {
    public func addMemory(_ text: String) async {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let service, !trimmed.isEmpty else { return }
        do {
            if let note = try await service.addMemory(personaId: personaId, text: trimmed) {
                panel?.notes.insert(note, at: 0)
            }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func deleteMemory(_ note: MemoryNote) async {
        guard let service else { return }
        do {
            try await service.deleteMemory(personaId: personaId, noteId: note.id)
            panel?.notes.removeAll { $0.id == note.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func clearMemory() async {
        guard let service else { return }
        do {
            try await service.clearMemory(personaId: personaId)
            panel?.notes = []
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }
}
