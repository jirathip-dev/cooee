import CooeeFFI
import Foundation

/// Bots, and the agents and models they can use.
public protocol BotService: ChatService {
    func personas() async throws -> [PersonaDetail]
    func persona(id: String) async throws -> PersonaDetail
    /// What the sheet of bot `id` opens with; none: a new bot's.
    func botSheet(id: String?) async throws -> BotSheet
    func saveBot(was: BotDraft, now: BotDraft) async throws -> PersonaDetail
    func deletePersona(id: String) async throws
    func personaPanel(id: String) async throws -> PersonaPanelData
    func agents() async throws -> [AgentOption]
    func models() async throws -> [ModelOffer]
}

extension CooeeClient: BotService {}

extension PersonaCard {
    init(_ bot: PersonaDetail) {
        self.init(
            id: bot.id, name: bot.name, chief: bot.chief, pinned: bot.pinned, bird: bot.bird, agent: bot.agent,
            model: bot.model, job: bot.character)
    }
}
