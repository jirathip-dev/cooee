// Demo bots, and the agents and models they can use.
import CooeeFFI
import Foundation

extension FixtureService: BotService {
    public func personas() async throws -> [PersonaDetail] { store.with { $0.personas } }

    public func persona(id: String) async throws -> PersonaDetail {
        store.with { s in s.personas.first { $0.id == id } ?? s.personas[0] }
    }

    public func botSheet(id: String?) async throws -> BotSheet {
        let plans = Fixtures.samplePlans()
        guard let id else {
            return BotSheet(
                draft: BotDraft(
                    id: "", name: "", avatar: "bird-cockatoo-0", about: "", agent: "claude", account: "work",
                    model: "claude-opus-5-5", effort: "high"),
                plans: plans, removal: nil)
        }
        let bot = try await persona(id: id)
        return BotSheet(
            draft: BotDraft(
                id: bot.id, name: bot.name, avatar: bot.avatar, about: bot.character, agent: bot.agent,
                account: bot.account, model: bot.model, effort: bot.effort),
            plans: plans,
            removal: bot.chief ? nil : "Its 2 routines, 2 notes, 1 skill and rules go with it. Its chats stay. You can’t undo this.")
    }

    public func saveBot(was: BotDraft, now: BotDraft) async throws -> PersonaDetail {
        guard !(store.with { $0.personas.contains { $0.id != now.id && $0.name == now.name } }) else {
            throw FfiError.Http(status: 400, text: "\"\(now.name)\" needs a name of its own")
        }
        let bird = birdChoices(id: now.id, avatar: now.avatar).colors.first { $0.picked }?.bird
        return store.with { s in
            let at = s.personas.firstIndex { $0.id == now.id }
            var bot = at.map { s.personas[$0] } ?? PersonaDetail(
                id: "p-\(s.personas.count + 1)", name: "", chief: false, bird: PersonaBird(species: .galah, colorway: 0),
                avatar: nil, character: "", instructions: "", style: .chat, whoCanMessage: .anyone, folder: "",
                agent: "", model: "", effort: "", pinned: false, account: nil, mcp: [], version: "1")
            bot.name = now.name
            bot.avatar = now.avatar
            bot.bird = bird ?? bot.bird
            bot.character = now.about
            bot.agent = now.agent
            bot.account = now.account
            bot.model = now.model
            bot.effort = now.effort
            if let at { s.personas[at] = bot } else { s.personas.append(bot) }
            return bot
        }
    }

    /// Puts the bots made, changed and removed here on `home`.
    func settle(_ home: inout Sessions) {
        let bots = store.with { $0.personas }
        let known = Dictionary(uniqueKeysWithValues: home.personas.map { ($0.id, $0) })
        home.personas = bots.map { bot in
            var card = known[bot.id] ?? PersonaCard(bot)
            card.name = bot.name
            card.bird = bot.bird
            return card
        }
        let cards = Dictionary(uniqueKeysWithValues: home.personas.map { ($0.id, $0) })
        home.pinned = home.pinned.compactMap { pin in
            cards[pin.persona.id].map { PinnedBird(persona: $0, mood: pin.mood, unread: pin.unread) }
        }
        for at in home.rows.indices {
            guard let card = cards[home.rows[at].persona] else { continue }
            home.rows[at].title = card.name
            home.rows[at].bird = card.bird
        }
    }

    public func deletePersona(id: String) async throws {
        guard id != "chief" else { throw FfiError.Http(status: 400, text: "Chief can't be removed") }
        store.with { $0.personas.removeAll { $0.id == id } }
    }

    public func personaPanel(id: String) async throws -> PersonaPanelData {
        let answer = store.with { s in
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
        await store.with { $0.panelOnItsWay }?()
        return answer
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
                folder: "~/workspace", agent: "claude", model: "claude-sonnet-5-5", effort: "medium",
                pinned: true, account: "work", mcp: [ConnectorPick(server: "linear", account: "work")], version: "1"),
            PersonaDetail(
                id: "analyst", name: "Analyst", chief: false, bird: analyst.bird, avatar: "bird-galah-1",
                character: "Detail-focused financial analyst who checks filings against decks.",
                instructions: "Cite exact filing tables and flag discrepancies clearly.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/research/kestrel", agent: "codex", model: "gpt-5.5", effort: "medium",
                pinned: true, account: "personal", mcp: [ConnectorPick(server: "linear", account: "work")], version: "1"),
            PersonaDetail(
                id: "researcher", name: "Researcher", chief: false, bird: researcher.bird, avatar: "bird-cockatoo-2",
                character: "Primary-source researcher reading EDGAR filings and papers.",
                instructions: "Always verify numbers directly from source documents.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/research", agent: "claude", model: "claude-sonnet-5-5", effort: "high",
                pinned: true, account: "work", mcp: [ConnectorPick(server: "github", account: "personal")], version: "1"),
            PersonaDetail(
                id: "planner", name: "Planner", chief: false, bird: planner.bird, avatar: "bird-galah-2",
                character: "Calm weekly planner protecting deep-work blocks.",
                instructions: "Keep plans realistic and highlight deadlines first.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/notes", agent: "claude", model: "", effort: "medium",
                pinned: false, account: "work", mcp: [], version: "1"),
            PersonaDetail(
                id: "manager", name: "Account Manager", chief: false, bird: manager.bird, avatar: "bird-budgie-3",
                character: "Tracks renewals and customer follow-ups.",
                instructions: "Keep renewal dates and owners crisp.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/accounts", agent: "claude", model: "", effort: "medium",
                pinned: false, account: "work", mcp: [], version: "1"),
        ]
    }

    public static func sampleAgents() -> [AgentOption] {
        [
            AgentOption(
                id: "claude", name: "Claude Code", icon: "claude", provider: "anthropic",
                efforts: ["low", "medium", "high"], gaps: [], signIn: .ready),
            AgentOption(
                id: "codex", name: "Codex", icon: "codex", provider: "openai",
                efforts: ["low", "medium", "high"],
                gaps: [
                    AgentGap(kind: .fetch, words: "Codex never asks before fetching the web"),
                    AgentGap(kind: .search, words: "Codex never asks before searching"),
                ],
                signIn: .ready),
            AgentOption(
                id: "gemini", name: "Gemini CLI", icon: "gemini", provider: "google",
                efforts: ["medium"], gaps: [], signIn: .signedOut),
        ]
    }

    static func samplePlans() -> [ModelPlan] {
        sampleAgents().map { agent in
            let offer = sampleModels().first { $0.agent == agent.id }
            let usable = agent.signIn != .signedOut
            return ModelPlan(
                agent: agent.id, account: offer?.account,
                title: usable ? "\(agent.name ?? agent.id) · \(offer?.account ?? "")" : agent.name ?? agent.id,
                models: offer?.models ?? [], efforts: agent.efforts, usable: usable)
        }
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
