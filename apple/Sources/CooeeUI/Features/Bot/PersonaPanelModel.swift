// The bot panel's state (`@Observable`): what the server sent, the edit draft and the agent and model picker.
// Each feature's calls sit in its own folder, as `PersonaPanelModel+<Feature>.swift`.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class PersonaPanelModel {
    public var panel: PersonaPanelData?
    public var agents: [AgentOption] = []
    public var models: [ModelOffer] = []
    public var connectors: ConnectorsData?
    public var loading = false
    public var busy = false
    public var problem: String?
    public var draft: PersonaDetail?
    public internal(set) var rulesModel: RulesModel?

    @ObservationIgnored let service: PanelService?
    public let personaId: String
    @ObservationIgnored public internal(set) var threadId: String?

    public init(personaId: String, threadId: String? = nil, service: PanelService?) {
        self.personaId = personaId
        self.threadId = threadId
        self.service = service
    }

    /// The agent currently selected for this persona.
    public var currentAgent: AgentOption? {
        guard let id = panel?.persona.agent else { return nil }
        return agents.first { $0.id == id }
    }

    /// Friendly model display name for the header pill (`Sonnet 5.5`, `GPT-5.5`, or the agent's name).
    public var modelLabel: String {
        guard let persona = panel?.persona else { return "" }
        if !persona.model.isEmpty {
            for offer in models where offer.agent == persona.agent {
                if let entry = offer.models.first(where: { $0.id == persona.model }) { return entry.name }
            }
            return persona.model
        }
        return currentAgent?.name ?? (persona.agent.isEmpty ? "Default" : persona.agent)
    }

    public func load() async {
        guard let service else { return }
        loading = panel == nil
        defer { loading = false }
        do {
            async let p = service.personaPanel(id: personaId)
            async let a = service.agents()
            async let m = service.models()
            async let c = service.connectors()
            let (panelData, agentRows, modelOffers, connData) = try await (p, a, m, c)
            panel = panelData
            agents = agentRows
            models = modelOffers
            connectors = connData
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func beginEdit() {
        draft = panel?.persona
    }

    @discardableResult
    public func saveDraft() async -> PersonaDetail? {
        guard let service, let draft else { return nil }
        busy = true
        defer { busy = false }
        do {
            let saved = try await service.savePersona(draft: draft)
            panel?.persona = saved
            self.draft = nil
            problem = nil
            return saved
        } catch {
            problem = error.localizedDescription
            return nil
        }
    }

    @discardableResult
    public func deletePersona() async -> Bool {
        guard let service, let persona = panel?.persona, !persona.chief else { return false }
        busy = true
        defer { busy = false }
        do {
            try await service.deletePersona(id: persona.id)
            panel = nil
            draft = nil
            rulesModel = nil
            problem = nil
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }

    @discardableResult
    public func pickAgent(agent: String, account: String?, model: String) async -> Bool {
        guard let service, var updated = panel?.persona else { return false }
        updated.agent = agent
        updated.account = account
        updated.model = model
        busy = true
        defer { busy = false }
        do {
            let saved = try await service.savePersona(draft: updated)
            panel?.persona = saved
            problem = nil
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }

    public func teach(_ action: TeachAction) async {
        guard let service, let threadId else { return }
        do {
            try await service.teachPersona(personaId: personaId, thread: threadId, action: action.action)
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

}
