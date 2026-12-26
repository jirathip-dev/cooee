// One skill while its sheet is open: what is typed, and its calls.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class SkillEditor: Identifiable {
    public enum Doing { case save, remove }

    public let skill: SkillDraft
    public let bot: String
    public var name: String
    /// When the bot uses it.
    public var when: String
    public var text: String
    public private(set) var doing: Doing?
    public private(set) var problem: String?

    @ObservationIgnored private let personaId: String
    @ObservationIgnored private let service: SkillService
    /// Told after a change, and closes the sheet.
    @ObservationIgnored private let changed: () async -> Void

    init(
        skill: SkillDraft, personaId: String, bot: String, service: SkillService,
        changed: @escaping () async -> Void
    ) {
        self.skill = skill
        self.personaId = personaId
        self.bot = bot
        self.service = service
        self.changed = changed
        name = skillTitle(name: skill.name)
        when = skill.description
        text = skill.body
    }

    public var title: String { skillTitle(name: skill.name) }

    private var draft: SkillDraft { skillDraft(old: skill.name, typed: name, description: when, body: text) }

    public var canSave: Bool { doing == nil && draft != skill }

    public func save() async {
        guard canSave else { return }
        let draft = draft
        await change(.save) { [personaId, skill] in
            _ = try await $0.saveSkill(personaId: personaId, name: skill.name, draft: draft)
        }
    }

    public func remove() async {
        await change(.remove) { [personaId, skill] in
            try await $0.deleteSkill(personaId: personaId, name: skill.name)
        }
    }

    /// When a change can't be made, the sheet stays with what was typed and says why.
    private func change(_ what: Doing, _ make: (SkillService) async throws -> Void) async {
        guard doing == nil else { return }
        doing = what
        problem = nil
        defer { doing = nil }
        do {
            try await make(service)
            await changed()
        } catch {
            problem = error.localizedDescription
        }
    }
}
