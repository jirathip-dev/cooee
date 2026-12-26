// Demo bots, and the agents and models they can use.
import CooeeFFI
import Foundation

extension FixtureService: BotService {
    public func personas() async throws -> [PersonaDetail] { store.with { $0.personas } }

    public func persona(id: String) async throws -> PersonaDetail {
        store.with { s in s.personas.first { $0.id == id } ?? s.personas[0] }
    }

    public func savePersona(draft: PersonaDetail) async throws -> PersonaDetail {
        store.with { s in
            var saved = draft
            if saved.id.isEmpty { saved.id = "p-\(s.personas.count + 1)" }
            if let idx = s.personas.firstIndex(where: { $0.id == saved.id }) { s.personas[idx] = saved } else { s.personas.append(saved) }
            return saved
        }
    }

    public func deletePersona(id: String) async throws { store.with { $0.personas.removeAll { $0.id == id } } }

    public func personaPanel(id: String) async throws -> PersonaPanelData {
        store.with { s in
            let p = s.personas.first { $0.id == id } ?? s.personas[0]
            return PersonaPanelData(
                persona: p, routines: s.routines[p.id] ?? [], notes: s.notes[p.id] ?? [],
                skills: (s.skills[p.id] ?? []).map(Fixtures.skillRow),
                library: s.library.filter { lib in !(s.skills[p.id] ?? []).contains { $0.name == lib.name } }
                    .map(Fixtures.skillRow),
                teach: [
                    TeachAction(label: "Teach a skill", action: "skill"),
                    TeachAction(label: "Set up a routine", action: "routine"),
                ])
        }
    }

    public func agents() async throws -> [AgentOption] { Fixtures.sampleAgents() }
    public func models() async throws -> [ModelOffer] { Fixtures.sampleModels() }
}

extension Fixtures {
    public static func personaDetails() -> [PersonaDetail] {
        [
            PersonaDetail(
                id: "chief", name: "Chief", chief: true, bird: chief.bird, avatar: "bird-galah-0",
                character: "Steady coordinator who keeps routines, reminders and teams moving.",
                instructions: "Keep answers short and escalate risky runs for confirmation.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/workspace", agent: "claude", model: "claude-sonnet-5-5", effort: "Normal",
                pinned: true, account: "work", mcp: [ConnectorPick(server: "linear", account: "work")], version: "1"),
            PersonaDetail(
                id: "analyst", name: "Analyst", chief: false, bird: analyst.bird, avatar: "bird-galah-1",
                character: "Detail-focused financial analyst who checks filings against decks.",
                instructions: "Cite exact filing tables and flag discrepancies clearly.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/research/kestrel", agent: "codex", model: "gpt-5.5", effort: "Normal",
                pinned: true, account: "personal", mcp: [ConnectorPick(server: "linear", account: "work")], version: "1"),
            PersonaDetail(
                id: "researcher", name: "Researcher", chief: false, bird: researcher.bird, avatar: "bird-cockatoo-2",
                character: "Primary-source researcher reading EDGAR filings and papers.",
                instructions: "Always verify numbers directly from source documents.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/research", agent: "claude", model: "claude-sonnet-5-5", effort: "High",
                pinned: true, account: "work", mcp: [ConnectorPick(server: "github", account: "personal")], version: "1"),
            PersonaDetail(
                id: "planner", name: "Planner", chief: false, bird: planner.bird, avatar: "bird-galah-2",
                character: "Calm weekly planner protecting deep-work blocks.",
                instructions: "Keep plans realistic and highlight deadlines first.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/notes", agent: "claude", model: "", effort: "Normal",
                pinned: false, account: "work", mcp: [], version: "1"),
            PersonaDetail(
                id: "manager", name: "Account Manager", chief: false, bird: manager.bird, avatar: "bird-budgie-3",
                character: "Tracks renewals and customer follow-ups.",
                instructions: "Keep renewal dates and owners crisp.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/accounts", agent: "claude", model: "", effort: "Normal",
                pinned: false, account: "work", mcp: [], version: "1"),
        ]
    }

    public static func sampleAgents() -> [AgentOption] {
        [
            AgentOption(
                id: "claude", name: "Claude Code", icon: "claude", provider: "anthropic",
                efforts: ["Low", "Normal", "High"], gaps: [], signIn: .ready),
            AgentOption(
                id: "codex", name: "Codex", icon: "codex", provider: "openai",
                efforts: ["Low", "Normal", "High"],
                gaps: [
                    AgentGap(kind: .fetch, words: "Codex never asks before fetching the web"),
                    AgentGap(kind: .search, words: "Codex never asks before searching"),
                ],
                signIn: .ready),
            AgentOption(
                id: "gemini", name: "Gemini CLI", icon: "gemini", provider: "google",
                efforts: ["Normal"], gaps: [], signIn: .signedOut),
        ]
    }

    public static func sampleModels() -> [ModelOffer] {
        [
            ModelOffer(agent: "claude", account: "work", seen: ago(5), models: [
                ModelEntry(id: "claude-sonnet-5-5", name: "Sonnet 5.5"),
                ModelEntry(id: "claude-opus-5-5", name: "Opus 5.5"),
                ModelEntry(id: "claude-haiku-5-5", name: "Haiku 5.5"),
            ]),
            ModelOffer(agent: "codex", account: "personal", seen: ago(10), models: [
                ModelEntry(id: "gpt-5.5", name: "GPT-5.5"),
                ModelEntry(id: "o4-mini", name: "o4-mini"),
            ]),
            ModelOffer(agent: "gemini", account: "default", seen: ago(60), models: [
                ModelEntry(id: "gemini-2.5-pro", name: "Gemini 2.5 Pro"),
            ]),
        ]
    }
}
