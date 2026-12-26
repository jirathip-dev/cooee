// The ways to add a skill while their sheet is open: from the chat, from a link and from the library.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class SkillTeacher: Identifiable {
    public enum Doing: Equatable { case teach, read, add, library(String) }

    public let library: [SkillItem]
    public let bot: String
    public var link = ""
    /// The skill at the link, shown before it is saved.
    public var shown: LinkedSkill?
    public private(set) var doing: Doing?
    public var problem: String?

    @ObservationIgnored private let thread: String?
    @ObservationIgnored private let personaId: String
    @ObservationIgnored private let service: SkillService
    /// Told after a skill is added or asked for, and closes the sheet.
    @ObservationIgnored private let done: () async -> Void

    init(
        library: [SkillItem], thread: String?, personaId: String, bot: String, service: SkillService,
        done: @escaping () async -> Void
    ) {
        self.library = library
        self.thread = thread
        self.personaId = personaId
        self.bot = bot
        self.service = service
        self.done = done
    }

    public var hasChat: Bool { thread != nil }
    private var address: String { link.trimmingCharacters(in: .whitespacesAndNewlines) }
    public var canRead: Bool { doing == nil && !address.isEmpty }

    /// Asks the bot to write a skill from the chat; it comes back as a card to approve.
    public func teach() async {
        guard let thread else { return }
        await run(.teach) { [personaId] in
            try await $0.teachPersona(personaId: personaId, thread: thread, action: "skill")
            return true
        }
    }

    public func add(_ skill: SkillItem) async {
        await run(.library(skill.name)) { [personaId] in
            _ = try await $0.addLibrarySkill(personaId: personaId, name: skill.name)
            return true
        }
    }

    public func read() async {
        guard canRead else { return }
        let link = address
        await run(.read) { [personaId] in
            self.shown = try await $0.readSkillLink(personaId: personaId, link: link)
            return false
        }
    }

    /// Saves the shown skill, with the text it was shown with.
    public func addShown() async {
        guard let shown else { return }
        await run(.add) { [personaId] in
            _ = try await $0.addLinkedSkill(personaId: personaId, shown: shown)
            return true
        }
    }

    /// Makes one call at a time. The sheet closes once `call` says it is finished.
    private func run(_ what: Doing, _ call: (SkillService) async throws -> Bool) async {
        guard doing == nil else { return }
        doing = what
        problem = nil
        defer { doing = nil }
        do {
            if try await call(service) { await done() }
        } catch {
            problem = error.localizedDescription
        }
    }
}
