// What one bot has learned to do. The bot panel holds it and fills it when the panel loads.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class SkillsModel {
    public internal(set) var rows: [SkillItem] = []
    /// The library's skills it hasn't got.
    public internal(set) var library: [SkillItem] = []
    public var problem: String?
    /// The skill whose sheet is open.
    public var open: SkillEditor?
    /// The ways to add one, while their sheet is open.
    public var teaching: SkillTeacher?

    @ObservationIgnored private let service: SkillService?
    @ObservationIgnored private let personaId: String
    /// Loads the panel again after a change.
    @ObservationIgnored var reload: () async -> Void = {}

    public init(personaId: String, service: SkillService?) {
        self.personaId = personaId
        self.service = service
    }

    /// Reads a skill's text and opens it.
    public func edit(_ skill: SkillItem, bot: String) async {
        guard let service, open == nil else { return }
        do {
            let text = try await service.skill(personaId: personaId, name: skill.name)
            problem = nil
            open = SkillEditor(skill: text, personaId: personaId, bot: bot, service: service) { [weak self] in
                self?.open = nil
                await self?.reload()
            }
        } catch {
            problem = error.localizedDescription
        }
    }

    /// Opens the ways to add a skill. `thread` is the chat the bot can learn one from.
    public func teach(thread: String?, bot: String) {
        guard let service, teaching == nil else { return }
        problem = nil
        teaching = SkillTeacher(
            library: library, thread: thread, personaId: personaId, bot: bot, service: service
        ) { [weak self] in
            self?.teaching = nil
            await self?.reload()
        }
    }
}
