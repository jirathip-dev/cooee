import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

@MainActor private func editor(
    _ id: String?, _ service: FixtureService = FixtureService(),
    saved: @escaping (PersonaDetail) async -> Void = { _ in }, removed: @escaping () async -> Void = {}
) async throws -> BotEditor {
    BotEditor(sheet: try await service.botSheet(id: id), service: service, saved: saved, removed: removed)
}

@MainActor @Test func aNewBotNeedsANameAndIsOnHomeOnceMade() async throws {
    let app = AppModel(service: FixtureService())
    await app.refresh()
    await app.makeBot()
    let bot = try #require(app.newBot)
    #expect(bot.isNew && !bot.canSave && !bot.changed && bot.sheet.removal == nil)

    bot.draft.name = "Scout"
    #expect(bot.changed)
    bot.draft.about = "Finds quiet places."
    #expect(await bot.save())
    let made = try #require(app.sessions.personas.first { $0.name == "Scout" })
    #expect(app.newChat == nil)
    app.openMadeBot()
    #expect(app.newChat?.id == made.id)
}

@MainActor @Test func theFiveBirdsAreOfferedInFourNamedColours() async throws {
    let bot = try await editor(nil)
    #expect(bot.birds.birds.map(\.name) == ["Galah", "Budgie", "Wren", "Kookaburra", "Cockatoo"])
    bot.draft.avatar = bot.birds.birds.first { $0.name == "Wren" }?.avatar
    #expect(bot.birds.colors.count == 4 && bot.birds.colors.allSatisfy { $0.name == "Wren" && !$0.color.isEmpty })
    bot.draft.avatar = bot.birds.colors.last?.avatar
    #expect(bot.birds.colors.last?.picked == true)
}

@MainActor @Test func aBirdNoLongerOfferedStaysUntilAnotherIsPicked() async throws {
    let service = FixtureService()
    var sheet = try await service.botSheet(id: "analyst")
    sheet.draft.avatar = "bird-magpie-0"
    let bot = BotEditor(sheet: sheet, service: service, saved: { _ in })
    #expect(bot.birds.keeps != nil && bot.birds.colors.isEmpty)
    #expect(!bot.birds.birds.contains { $0.picked || $0.name == "Magpie" })
    bot.draft.name = "Numbers"
    #expect(bot.draft.avatar == "bird-magpie-0")
    bot.draft.avatar = bot.birds.birds[1].avatar
    #expect(bot.birds.keeps == nil && bot.birds.birds[1].picked)
}

@MainActor @Test func pickingAModelKeepsWhatIsTyped() async throws {
    let bot = try await editor("analyst")
    bot.draft.name = "Numbers"
    bot.draft.about = "Counts."
    let claude = try #require(bot.sheet.plans.first { $0.agent == "claude" && $0.usable })
    bot.pick("claude-opus-5-5", on: claude)
    #expect(bot.has("claude-opus-5-5", on: claude) && bot.model == "Opus 5.5")
    #expect(bot.draft.name == "Numbers" && bot.draft.about == "Counts.")
}

@MainActor @Test func aRefusedSaveSaysWhyAndKeepsTheDraft() async throws {
    var heard = false
    let bot = try await editor("analyst", saved: { _ in heard = true })
    bot.draft.name = "Chief"
    bot.draft.about = "Counts."
    #expect(await bot.save() == false)
    #expect(bot.problem?.contains("needs a name of its own") == true && !heard)
    #expect(bot.draft.name == "Chief" && bot.draft.about == "Counts." && bot.canSave)
    bot.draft.name = "Numbers"
    #expect(await bot.save())
    #expect(bot.problem == nil && heard)
}

@MainActor @Test func chiefIsEditedAndNeverRemoved() async throws {
    let service = FixtureService()
    let chief = try await editor("chief", service)
    #expect(chief.sheet.removal == nil && chief.birds.birds.count == 1)
    #expect(await chief.remove() == false)
    chief.draft.about = "Runs the house."
    #expect(await chief.save())
    #expect(try await service.persona(id: "chief").character == "Runs the house.")
}

@MainActor @Test func aRemovedBotLeavesHomeAndItsChatStaysOpen() async throws {
    let app = AppModel(service: FixtureService())
    await app.refresh()
    app.open(try #require(app.sessions.rows.first { $0.persona == "analyst" }))
    app.showPanel = true
    let panel = app.panelModel(for: "analyst", threadId: app.chat?.id)
    await panel.load()
    await panel.edit(changed: {}, removed: {})
    #expect(panel.editor?.sheet.removal?.contains("Its chats stay.") == true)
    #expect(await panel.editor?.remove() == true)
    await app.removed("analyst")
    #expect(!app.sessions.personas.contains { $0.id == "analyst" })
    #expect(app.chat != nil && app.chat?.persona == nil && !app.showPanel)
}

@MainActor @Test func aRenamedBotIsRenamedInItsOpenChat() async throws {
    let service = FixtureService()
    let app = AppModel(service: service)
    await app.refresh()
    app.open(try #require(app.sessions.rows.first { $0.persona == "analyst" }))
    let bot = try await editor("analyst", service) { _ in await app.refresh() }
    bot.draft.name = "Numbers"
    #expect(await bot.save())
    #expect(app.chat?.persona?.name == "Numbers")
}
