// The design frames' data (`docs/design`, `tool-rows`, `chat-format`): Chief, Analyst, Researcher, Planner and
// Account Manager, Analyst's Kestrel Q3 chat mid-turn and Researcher's cards. Previews, screenshots and the app's
// `-fixtures` mode draw these; nothing here talks to a server.
import CooeeFFI
import Foundation

public enum Fixtures {
    static func persona(
        _ id: String, _ name: String, _ avatar: PersonaBird, model: String = "", chief: Bool = false, job: String
    ) -> PersonaCard {
        PersonaCard(
            id: id, name: name, chief: chief, pinned: chief || id != "planner", bird: avatar, agent: "claude",
            model: model, job: job)
    }

    public static let chief = persona("chief", "Chief", PersonaBird(species: .galah, colorway: 0), chief: true, job: "Runs errands")
    public static let analyst = persona("analyst", "Analyst", PersonaBird(species: .galah, colorway: 1), model: "GPT-5.5", job: "Checks the numbers")
    public static let researcher = persona(
        "researcher", "Researcher", PersonaBird(species: .cockatoo, colorway: 2), model: "Sonnet 5.5", job: "Finds things out")
    public static let planner = persona("planner", "Planner", PersonaBird(species: .galah, colorway: 2), job: "Keeps your calendar")
    public static let manager = persona("manager", "Account Manager", PersonaBird(species: .budgie, colorway: 3), job: "Invoices and post")

    static func ago(_ minutes: Double, now: Date = .now) -> UInt64 {
        UInt64((now.timeIntervalSince1970 - minutes * 60) * 1000)
    }

    static func row(_ p: PersonaCard, _ last: String, _ tone: Tone, _ mood: BirdMood, _ minutes: Double, unseen: UInt32)
        -> SessionRow
    {
        SessionRow(
            id: "t-\(p.id)", title: p.name, last: last, tone: tone, mood: mood, bird: p.bird, persona: p.id,
            at: ago(minutes), unseen: unseen, members: [],
            about: ChatAbout(unread: unseen > 0, muted: false, pinned: p.chief ? nil : p.pinned, bot: p.id))
    }

    public static var sessions: Sessions {
        Sessions(
            pinned: [
                PinnedBird(persona: chief, mood: .idle, unread: 0),
                PinnedBird(persona: analyst, mood: .working, unread: 2),
                PinnedBird(persona: researcher, mood: .needsYou, unread: 1),
            ],
            rows: [
                row(analyst, "Adding up the quarterly export…", .working, .working, 0, unseen: 2),
                row(researcher, "Allow fetch sec.gov/cgi-bin/browse-edgar?", .needs, .needsYou, 12, unseen: 1),
                row(planner, "Your week plan is up for review", .working, .idle, 20, unseen: 1),
                row(chief, "Every Monday at 09:00 I'll check the renewals", .done, .idle, 2, unseen: 0),
                row(manager, "Due this month: Acme 14 Nov, Birch 21 Nov", .plain, .idle, 60, unseen: 0),
            ],
            personas: [chief, analyst, researcher, planner, manager])
    }

    static func item(_ id: UInt64, _ body: ItemBody, text: String? = nil) -> ChatItem {
        ChatItem(
            id: id, at: ago(max(0, 20 - Double(id))), seq: id, speaker: "", kind: "", text: text, reactions: [], body: body,
            encoded: "")
    }

    static func tool(_ id: UInt64, _ kind: Kind, _ subject: String, _ status: ToolStatus) -> ChatItem {
        item(id, .tool(kind: kind, subject: subject, status: status))
    }

    public static let analystReply = """
        Q3 revenue was **$4.1M**, up 12% on Q2. The deck *agrees* with the filing.

        | Quarter | Revenue | Change |
        |---|--:|--:|
        | Q2 | $3.66M | 4% |
        | Q3 | $4.10M | 12% |

        ```sql
        select quarter, revenue from filings where company = 'kestrel' -- 10-Q
        ```
        """

    public static var analystItems: [ChatItem] {
        [
            item(1, .you(text: "Summarise Kestrel's Q3 filing and check the revenue table in the deck.",
                         files: ["q3-deck.pdf"], voice: false)),
            tool(2, .search, "sec.gov Kestrel 10-Q", .done),
            tool(3, .fetch, "sec.gov/Archives/edgar/data/kestrel/10q.htm", .done),
            tool(4, .read, "q3-deck.pdf", .done),
            item(5, .agent(text: analystReply)),
            tool(6, .read, "q3-deck.pdf, page 9", .done),
            tool(7, .run, "python check_revenue.py --quarter q3", .failed),
            tool(8, .search, "Kestrel Q2 restatement", .running),
        ]
    }

    public static var analystTurn: TurnState {
        TurnState(
            text: "Checking page 9 against the 10-Q now", state: "working", note: nil, context: nil,
            capabilities: nil, effort: "Normal", policy: .ask)
    }

    public static let queued = [
        QueuedMessage(text: "Also compare it with Q2", randomId: "q1", files: [], voice: false, routine: nil,
                      denied: nil, acted: nil)
    ]
}
