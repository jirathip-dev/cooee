// A bot's skills: opening, changing and removing one, the ways to add one, and what a refused call leaves.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

/// The server's refusal, as the Rust client throws it.
private let skillRefused = FfiError.Http(status: 400, text: "No room for it")

extension FakeService: SkillService {
    func skill(personaId: String, name: String) async throws -> SkillDraft { throw skillRefused }
    func saveSkill(personaId: String, name: String, draft: SkillDraft) async throws -> SkillDraft { throw skillRefused }
    func deleteSkill(personaId: String, name: String) async throws { throw skillRefused }
    func addLibrarySkill(personaId: String, name: String) async throws -> PersonaPanelData { throw skillRefused }
    func readSkillLink(personaId: String, link: String) async throws -> LinkedSkill { throw skillRefused }
    func addLinkedSkill(personaId: String, shown: LinkedSkill) async throws -> LinkedSkill { throw skillRefused }
    func teachPersona(personaId: String, thread: String, action: String) async throws { throw skillRefused }
}

@MainActor private func chief() async -> SkillsModel {
    let model = PersonaPanelModel(personaId: "chief", threadId: "t-chief", service: FixtureService())
    await model.load()
    // The panel model reloads the rows, so it has to outlive this call.
    kept.append(model)
    return model.skills
}

@MainActor private var kept: [PersonaPanelModel] = []

@MainActor @Test func aSkillIsOpenedChangedAndRemoved() async throws {
    let skills = await chief()
    await skills.edit(try #require(skills.rows.first), bot: "Chief")
    let open = try #require(skills.open)
    #expect(open.title == "Trip notes" && open.when == "Turns plans into a page" && open.text.hasPrefix("1. "))
    #expect(!open.canSave)
    open.name = " Trip plans "
    open.text = "1. Ask first."
    await open.save()
    #expect(skills.open == nil && skills.rows.map(\.name) == ["trip-plans"])
    await skills.edit(try #require(skills.rows.first), bot: "Chief")
    #expect(skills.open?.text == "1. Ask first.")
    await skills.open?.remove()
    #expect(skills.open == nil && skills.rows.isEmpty)
}

@MainActor @Test func aSkillIsAddedFromTheLibraryAndLeavesIt() async throws {
    let skills = await chief()
    skills.teach(thread: "t-chief", bot: "Chief")
    let teacher = try #require(skills.teaching)
    #expect(teacher.hasChat && teacher.library.map(\.name) == ["meeting-notes", "packing"])
    await teacher.add(teacher.library[1])
    #expect(skills.teaching == nil && skills.rows.map(\.name) == ["trip-notes", "packing"])
    #expect(skills.library.map(\.name) == ["meeting-notes"])
}

@MainActor @Test func aLinkedSkillIsShownBeforeItIsAdded() async throws {
    let skills = await chief()
    skills.teach(thread: nil, bot: "Chief")
    let teacher = try #require(skills.teaching)
    #expect(!teacher.hasChat && !teacher.canRead)
    teacher.link = "packing"
    await teacher.read()
    #expect(teacher.shown == nil && teacher.problem == "The link must start with https://." && teacher.link == "packing")
    teacher.link = " https://skills.sh/acme/skills/packing-light "
    await teacher.read()
    #expect(teacher.problem == nil && teacher.shown?.skill.body.isEmpty == false)
    #expect(skills.teaching != nil && skills.rows.count == 1)
    await teacher.addShown()
    #expect(skills.teaching == nil && skills.rows.last?.name == "packing-light")
}

@MainActor @Test func aBotIsAskedToWriteASkillFromItsChat() async throws {
    let skills = await chief()
    skills.teach(thread: "t-chief", bot: "Chief")
    await skills.teaching?.teach()
    #expect(skills.teaching == nil && skills.rows.count == 1)
}

@MainActor @Test func aRefusedSkillCallSaysWhyAndKeepsWhatWasTyped() async throws {
    let row = SkillItem(name: "trip-notes", description: "Turns plans into a page")
    let skills = SkillsModel(personaId: "chief", service: FakeService())
    skills.rows = [row]
    await skills.edit(row, bot: "Chief")
    #expect(skills.open == nil && skills.problem == "No room for it")

    let draft = SkillDraft(name: "trip-notes", description: "Turns plans into a page", body: "1. Pack")
    let editor = SkillEditor(skill: draft, personaId: "chief", bot: "Chief", service: FakeService()) {
        Issue.record("a refused change closes nothing")
    }
    editor.text = "1. Pack a hat"
    await editor.save()
    #expect(editor.problem == "No room for it" && editor.text == "1. Pack a hat")
    #expect(editor.doing == nil && editor.canSave)
    await editor.remove()
    #expect(editor.problem == "No room for it")

    skills.library = [row]
    skills.teach(thread: "t-chief", bot: "Chief")
    let teacher = try #require(skills.teaching)
    #expect(skills.problem == nil)
    teacher.link = "https://skills.sh/acme/kit"
    teacher.shown = LinkedSkill(link: teacher.link, skill: draft, commit: "1", source: "")
    for call in [{ await teacher.teach() }, { await teacher.add(row) }, { await teacher.read() }, { await teacher.addShown() }] {
        teacher.problem = nil
        await call()
        #expect(teacher.problem == "No room for it" && teacher.doing == nil && skills.teaching != nil)
    }
    #expect(teacher.link == "https://skills.sh/acme/kit" && teacher.shown?.skill == draft)
}
