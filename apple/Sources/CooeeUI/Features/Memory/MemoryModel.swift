// What one bot remembers. The bot panel holds it and fills it when the panel loads.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class MemoryModel {
    /// Newest first.
    public internal(set) var notes: [MemoryNote] = []
    public private(set) var busy = false
    public var problem: String?

    @ObservationIgnored private let service: MemoryService?
    public let personaId: String

    public init(personaId: String, service: MemoryService?) {
        self.personaId = personaId
        self.service = service
    }

    /// The panel's line about them.
    public var count: String {
        switch notes.count {
        case 0: "Nothing yet"
        case 1: "1 note"
        default: "\(notes.count) notes"
        }
    }

    /// Whether `text` is something to save: not blank, and not what `note` says already.
    public func canSave(_ text: String, over note: MemoryNote? = nil) -> Bool {
        let text = trimmed(text)
        return !busy && !text.isEmpty && text != note?.text
    }

    /// Returns false when the note was not saved, so the sheet can keep its text.
    @discardableResult
    public func add(_ text: String) async -> Bool {
        guard canSave(text) else { return false }
        return await change { [personaId] service in
            let note = try await service.addMemory(personaId: personaId, text: self.trimmed(text))
            if let note { self.put(note) }
        }
    }

    /// Puts `text` in place of what `note` says. Returns false when it was not saved.
    @discardableResult
    public func edit(_ note: MemoryNote, to text: String) async -> Bool {
        guard canSave(text, over: note) else { return false }
        return await change { [personaId] service in
            let note = try await service.editMemory(personaId: personaId, noteId: note.id, text: self.trimmed(text))
            if let note { self.put(note) }
        }
    }

    @discardableResult
    public func delete(_ note: MemoryNote) async -> Bool {
        await change { [personaId] service in
            try await service.deleteMemory(personaId: personaId, noteId: note.id)
            self.notes.removeAll { $0.id == note.id }
        }
    }

    @discardableResult
    public func clear() async -> Bool {
        await change { [personaId] service in
            try await service.clearMemory(personaId: personaId)
            self.notes = []
        }
    }

    /// Makes one change at a time, and says why when it can't be made.
    private func change(_ make: (MemoryService) async throws -> Void) async -> Bool {
        guard let service, !busy else { return false }
        busy = true
        problem = nil
        defer { busy = false }
        do {
            try await make(service)
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }

    /// A note the bot already has keeps its place.
    private func put(_ note: MemoryNote) {
        if let at = notes.firstIndex(where: { $0.id == note.id }) {
            notes[at] = note
        } else {
            notes.insert(note, at: 0)
        }
    }

    private func trimmed(_ text: String) -> String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
}
