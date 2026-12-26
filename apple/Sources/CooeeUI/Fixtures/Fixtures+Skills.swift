// Demo skills, and the library and link they come from.
import CooeeFFI
import Foundation

private struct Refused: LocalizedError {
    var errorDescription: String?

    init(_ why: String) { errorDescription = why }
}

extension FixtureService: SkillService {
    public func skill(personaId: String, name: String) async throws -> SkillDraft {
        let found = store.with { $0.skills[personaId]?.first { $0.name == name } }
        guard let found else { throw Refused("There is no skill “\(skillTitle(name: name))” any more.") }
        return found
    }

    public func saveSkill(personaId: String, name: String, draft: SkillDraft) async throws -> SkillDraft {
        try store.with { s in
            let mine = s.skills[personaId] ?? []
            guard let at = mine.firstIndex(where: { $0.name == name }) else {
                throw Refused("There is no skill “\(skillTitle(name: name))” any more.")
            }
            guard draft.name == name || !mine.contains(where: { $0.name == draft.name }) else {
                throw Refused("There is a skill “\(skillTitle(name: draft.name))” already.")
            }
            s.skills[personaId]?[at] = draft
            return draft
        }
    }

    public func deleteSkill(personaId: String, name: String) async throws {
        store.with { $0.skills[personaId]?.removeAll { $0.name == name } }
    }

    public func addLibrarySkill(personaId: String, name: String) async throws -> PersonaPanelData {
        store.with { s in
            if let found = s.library.first(where: { $0.name == name }) { s.skills[personaId, default: []].append(found) }
        }
        return try await personaPanel(id: personaId)
    }

    public func readSkillLink(personaId: String, link: String) async throws -> LinkedSkill {
        guard link.hasPrefix("https://") else { throw Refused("The link must start with https://.") }
        return LinkedSkill(
            link: link, skill: Fixtures.linkedSkill(), commit: String(repeating: "1", count: 40),
            source: "https://github.com/acme/skills/blob/main/packing-light/SKILL.md")
    }

    public func addLinkedSkill(personaId: String, shown: LinkedSkill) async throws -> LinkedSkill {
        store.with { $0.skills[personaId, default: []].append(shown.skill) }
        return shown
    }

    public func teachPersona(personaId: String, thread: String, action: String) async throws {}
}

extension Fixtures {
    static func skillRow(_ skill: SkillDraft) -> SkillItem {
        SkillItem(name: skill.name, description: skill.description)
    }

    static func linkedSkill() -> SkillDraft {
        SkillDraft(
            name: "packing-light", description: "Fits a trip into one bag",
            body: "1. Ask how many nights and what the weather is.\n2. List clothes that go with each other.\n3. Leave out what you can buy there.")
    }

    public static func sampleSkills() -> [String: [SkillDraft]] {
        let edgar = SkillDraft(
            name: "sec-edgar", description: "Fetch and parse SEC 10-Q/10-K filings",
            body: "1. Find the company on EDGAR.\n2. Read the newest 10-Q and 10-K.\n3. Give each number with its page.")
        return [
            "analyst": [edgar],
            "researcher": [edgar],
            "chief": [
                SkillDraft(
                    name: "trip-notes", description: "Turns plans into a page",
                    body: "1. Collect the times, places and bookings from the chat.\n2. Put them on one page, in order of the day.\n3. Add what to bring at the end.\n\nKeep it to one screen on a phone."),
            ],
        ]
    }

    public static func sampleLibrary() -> [SkillDraft] {
        [
            SkillDraft(
                name: "meeting-notes", description: "Turn a meeting into decisions and next steps",
                body: "1. List the decisions.\n2. List who does what, and by when."),
            SkillDraft(
                name: "packing", description: "Make a packing list for a trip",
                body: "1. Ask where, how long and the weather.\n2. List clothes by count."),
        ]
    }
}
