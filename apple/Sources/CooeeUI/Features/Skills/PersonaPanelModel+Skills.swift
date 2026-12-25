import CooeeFFI
import Foundation

// The bot panel's skill calls.
extension PersonaPanelModel {
    public func addLibrarySkill(_ skill: SkillItem) async {
        guard let service else { return }
        do {
            panel = try await service.addLibrarySkill(personaId: personaId, name: skill.name)
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }
}
