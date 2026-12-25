import CooeeFFI
import Foundation

/// What a bot remembers.
public protocol MemoryService: ChatService {
    func addMemory(personaId: String, text: String) async throws -> MemoryNote?
    func editMemory(personaId: String, noteId: String, text: String) async throws -> MemoryNote?
    func deleteMemory(personaId: String, noteId: String) async throws
    func clearMemory(personaId: String) async throws
}

extension CooeeClient: MemoryService {}
