// Demo skills, and the library they come from.
import CooeeFFI
import Foundation

extension FixtureService: SkillService {
    public func addLibrarySkill(personaId: String, name: String) async throws -> PersonaPanelData {
        store.with { s in
            if let found = s.library.first(where: { $0.name == name }) { s.skills[personaId, default: []].append(found) }
        }
        return try await personaPanel(id: personaId)
    }

    public func teachPersona(personaId: String, thread: String, action: String) async throws {}
}

extension Fixtures {
    public static func sampleSkills() -> [String: [SkillItem]] {
        [
            "analyst": [SkillItem(name: "sec-edgar", description: "Fetch and parse SEC 10-Q/10-K filings")],
            "researcher": [SkillItem(name: "sec-edgar", description: "Fetch and parse SEC 10-Q/10-K filings")],
        ]
    }

    public static func sampleLibrary() -> [SkillItem] {
        [
            SkillItem(name: "pdf-tables", description: "Extract clean markdown tables from slide decks"),
            SkillItem(name: "csv-diff", description: "Compare quarterly CSV exports row by row"),
        ]
    }
}
