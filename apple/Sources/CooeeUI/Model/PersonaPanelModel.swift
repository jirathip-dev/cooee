// Persona Panel state (`@Observable`): panel sections (routines, memory, skills, connectors), persona edit draft,
// and agent/model picker selection.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class PersonaPanelModel {
    public var panel: PersonaPanelData?
    public var agents: [AgentOption] = []
    public var models: [ModelOffer] = []
    public var connectors: ConnectorsData?
    public var terminals: [TerminalShellInfo] = []
    public var loading = false
    public var busy = false
    public var problem: String?
    public var draft: PersonaDetail?
    public private(set) var rulesModel: RulesModel?

    @ObservationIgnored private let service: PanelService?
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
            terminals = (try? await service.terminals()) ?? []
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

    /// Prepares a stable `RulesModel` for the active Rules sheet presentation so parent re-renders
    /// never recreate it mid-session.
    @discardableResult
    public func openRules(service overrideService: PanelService? = nil) -> RulesModel? {
        guard let persona = panel?.persona else { return nil }
        let created = RulesModel(
            personaId: persona.id,
            personaName: persona.name,
            agent: currentAgent,
            service: overrideService ?? service
        )
        rulesModel = created
        return created
    }

    /// Clears the active `RulesModel` once the Rules sheet finishes dismissing.
    public func clearRules() {
        rulesModel = nil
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

    public func toggleRoutine(_ routine: RoutineItem) async {
        guard let service else { return }
        do {
            try await service.setRoutinePaused(id: routine.id, paused: routine.on)
            await load()
        } catch {
            problem = error.localizedDescription
        }
    }

    public func deleteRoutine(_ routine: RoutineItem) async {
        guard let service else { return }
        do {
            try await service.deleteRoutine(id: routine.id)
            panel?.routines.removeAll { $0.id == routine.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func addLibrarySkill(_ skill: SkillItem) async {
        guard let service else { return }
        do {
            panel = try await service.addLibrarySkill(personaId: personaId, name: skill.name)
            problem = nil
        } catch {
            problem = error.localizedDescription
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

    public func addMemory(_ text: String) async {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let service, !trimmed.isEmpty else { return }
        do {
            if let note = try await service.addMemory(personaId: personaId, text: trimmed) {
                panel?.notes.insert(note, at: 0)
            }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func deleteMemory(_ note: MemoryNote) async {
        guard let service else { return }
        do {
            try await service.deleteMemory(personaId: personaId, noteId: note.id)
            panel?.notes.removeAll { $0.id == note.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func clearMemory() async {
        guard let service else { return }
        do {
            try await service.clearMemory(personaId: personaId)
            panel?.notes = []
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }

    public func setConnectors(_ picks: [ConnectorPick]) async {
        guard let service else { return }
        do {
            let saved = try await service.setPersonaConnectors(personaId: personaId, picks: picks)
            panel?.persona = saved
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }
}
