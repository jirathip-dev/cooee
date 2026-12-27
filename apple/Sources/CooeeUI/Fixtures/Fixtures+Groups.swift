// The approved group chat (`docs/design` ios-group), and the groups made in demo mode.
import CooeeFFI
import Foundation

extension Fixtures {
    static let trip = group("t-trip", "Friday trip", [chief, planner, researcher], last: "Planner: Breakfast at 10:15")

    static func group(_ id: String, _ title: String, _ bots: [PersonaCard], last: String) -> SessionRow {
        SessionRow(
            id: id, title: title, last: last, tone: .plain, mood: .idle, bird: bots[0].bird, persona: "", at: ago(0),
            unseen: 0, members: bots.map(seated), about: ChatAbout(unread: false, muted: false, pinned: nil, bot: nil))
    }

    static func seated(_ bot: PersonaCard) -> Seated {
        Seated(
            id: bot.id, name: bot.name, bird: bot.bird, job: bot.job, handle: bot.name.replacingOccurrences(of: " ", with: ""))
    }

    static func said(_ id: UInt64, _ who: PersonaCard, _ text: String) -> ChatItem {
        var item = item(id, .agent(text: text))
        item.speaker = who.id
        return item
    }

    /// Two bots have answered, and the third asks before it goes on.
    static var tripPage: ThreadPage {
        var asked = item(1, .you(text: "Plan Friday at Island Bay for two", files: [], voice: false))
        asked.speaker = "owner"
        let ask = AskCard(
            title: "Use your Mini?",
            details: [
                .say("Researcher wants to run this on your Mini, not on its own computer."), .code("ls ~/Documents/Travel"),
            ],
            options: [
                option("allow", "Allow once", "allow_once"), option("always", "Always allow", "allow_always"),
                option("deny", "Deny", "reject_once"),
            ],
            secret: false)
        let turn = TurnState(
            text: "", state: "blocked", note: nil, context: nil, capabilities: nil, effort: nil, policy: nil)
        return ThreadPage(
            items: [
                asked,
                said(2, chief, "The 9:20 ferry gets you there at 9:55. @Planner, can you fit the day around it?"),
                said(3, planner, "Breakfast at 10:15, the lighthouse walk at 11:30, then the 3:40 ferry."),
            ],
            skippedBefore: 0, turn: turn, queue: [], pending: nil, cursor: "",
            asks: [RoomAskEvent(member: "researcher", session: "s-trip", item: card(1, .ask(ask: ask)), waits: true)],
            taking: RoomTurn(member: "researcher", reason: .round, doing: ""))
    }
}

extension FixtureService: GroupService {
    func createGroup(title: String, members: [String], randomId: String) async throws -> String {
        let bots = members.compactMap { id in Fixtures.sessions.personas.first { $0.id == id } }
        let title = title.isEmpty ? bots.map(\.name).joined(separator: ", ") : title
        store.with { $0.groups.insert(Fixtures.group("t-\(randomId)", title, bots, last: ""), at: 0) }
        return "t-\(randomId)"
    }

    func seatBot(thread: String, bot: String, at: UInt32?) async throws {
        guard let card = Fixtures.sessions.personas.first(where: { $0.id == bot }) else { return }
        change(thread) { group in
            group.members.removeAll { $0.id == bot }
            group.members.insert(Fixtures.seated(card), at: at.map(Int.init) ?? group.members.count)
        }
    }

    func unseatBot(thread: String, bot: String) async throws {
        change(thread) { $0.members.removeAll { $0.id == bot } }
    }

    func change(_ thread: String, _ make: (inout SessionRow) -> Void) {
        store.with { if let at = $0.groups.firstIndex(where: { $0.id == thread }) { make(&$0.groups[at]) } }
    }
}
