import CooeeFFI
import Foundation

/// Bots, and the agents and models they can use.
public protocol BotService: ChatService {
    func personas() async throws -> [PersonaDetail]
    func persona(id: String) async throws -> PersonaDetail
    func savePersona(draft: PersonaDetail) async throws -> PersonaDetail
    func deletePersona(id: String) async throws
    func personaPanel(id: String) async throws -> PersonaPanelData
    func agents() async throws -> [AgentOption]
    func models() async throws -> [ModelOffer]
}

extension CooeeClient: BotService {}
