import CooeeFFI
import Foundation

/// What a bot has learned to do.
public protocol SkillService: ChatService {
    func addLibrarySkill(personaId: String, name: String) async throws -> PersonaPanelData
    func teachPersona(personaId: String, thread: String, action: String) async throws
}

extension CooeeClient: SkillService {}
