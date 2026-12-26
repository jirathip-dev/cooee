// The bot panel's state (`@Observable`): what the server sent, and the sheet that edits the bot.
// A feature keeps its own state in a model held here, or adds a call as `PersonaPanelModel+<Feature>.swift`.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class PersonaPanelModel {
    public var panel: PersonaPanelData?
    public var agents: [AgentOption] = []
    public var models: [ModelOffer] = []
    public var loading = false
    public var problem: String?
    var editor: BotEditor?
    public internal(set) var rulesModel: RulesModel?
    public let connectors: BotConnectorsModel
    public let memory: MemoryModel
    public let routines: RoutinesModel
    public let skills: SkillsModel

    @ObservationIgnored let service: PanelService?
    public let personaId: String
    @ObservationIgnored public internal(set) var threadId: String?

    public init(
        personaId: String, threadId: String? = nil, service: PanelService?,
        connectors store: ConnectorsStore = ConnectorsStore()
    ) {
        self.personaId = personaId
        self.threadId = threadId
        self.service = service
        connectors = BotConnectorsModel(
            personaId: personaId, connectors: ConnectorsModel(service: service, store: store))
        memory = MemoryModel(personaId: personaId, service: service)
        routines = RoutinesModel(service: service)
        skills = SkillsModel(personaId: personaId, service: service)
        routines.reload = { [weak self] in await self?.load() }
        connectors.changed = { [weak self] in self?.panel?.persona = $0 }
        skills.reload = { [weak self] in await self?.load() }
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
        problem = nil
        memory.problem = nil
        routines.problem = nil
        skills.problem = nil
        defer { loading = false }
        let asked = connectors.connectors.store.ask()
        do {
            async let p = service.personaPanel(id: personaId)
            async let a = service.agents()
            async let m = service.models()
            async let c = service.connectors()
            let (panelData, agentRows, modelOffers, connData) = try await (p, a, m, c)
            show(panelData, asked: asked)
            agents = agentRows
            models = modelOffers
            connectors.connectors.store.keep(connData, asked: asked)
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    /// Takes a fresh panel from the server and hands each feature its part.
    private func show(_ data: PersonaPanelData, asked: Int) {
        panel = data
        connectors.show(data.persona.mcp, asked: asked)
        memory.notes = data.notes
        routines.rows = data.routines
        skills.rows = data.skills
        skills.library = data.library
    }

    /// Opens the sheet that edits this bot. `changed` hears of a save, `removed` of its end.
    func edit(changed: @escaping () -> Void, removed: @escaping () -> Void) async {
        guard let service, editor == nil else { return }
        do {
            let sheet = try await service.botSheet(id: personaId)
            problem = nil
            editor = BotEditor(
                sheet: sheet, service: service,
                saved: { [weak self] bot in
                    self?.panel?.persona = bot
                    changed()
                },
                removed: { [weak self] in
                    self?.panel = nil
                    removed()
                })
        } catch {
            problem = error.localizedDescription
        }
    }
}
