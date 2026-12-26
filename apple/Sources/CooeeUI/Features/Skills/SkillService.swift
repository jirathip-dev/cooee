import CooeeFFI
import Foundation

/// What a bot has learned to do.
public protocol SkillService: ChatService {
    func skill(personaId: String, name: String) async throws -> SkillDraft
    func saveSkill(personaId: String, name: String, draft: SkillDraft) async throws -> SkillDraft
    func deleteSkill(personaId: String, name: String) async throws
    func addLibrarySkill(personaId: String, name: String) async throws -> PersonaPanelData
    func readSkillLink(personaId: String, link: String) async throws -> LinkedSkill
    func addLinkedSkill(personaId: String, shown: LinkedSkill) async throws -> LinkedSkill
    func teachPersona(personaId: String, thread: String, action: String) async throws
}

extension CooeeClient: SkillService {}
