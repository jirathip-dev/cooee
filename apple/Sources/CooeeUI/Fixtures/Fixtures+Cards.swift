// The approved cards (`docs/design` ios-cards), and the service the fixtures answer from.
import CooeeFFI
import Foundation

extension Fixtures {
    static func option(_ id: String, _ label: String, _ kind: String, faceId: Bool = false) -> AskOption {
        AskOption(id: id, label: label, kind: kind, faceId: faceId)
    }

    static func card(_ id: UInt64, _ card: CardView, folded: Folded? = nil) -> ChatItem {
        item(id, .card(card: card, folded: folded))
    }

    static func choice(_ question: String, _ options: [String]) -> CardView {
        .choice(
            question: question, options: options.map { CardOption(value: $0, label: $0) }, recommended: nil, other: nil)
    }

    public static var researcherItems: [ChatItem] {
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
        let fallback = """
            {"id":5,"at":1,"seq":0,"kind":"approval","tool":"The limit was reached","form":"fallback","options":[
            {"id":"codex","name":"ChatGPT · work","kind":""},{"id":"wait","name":"Wait","kind":""}]}
            """
        var capped = item(5, .note(text: "The limit was reached"))
        capped.encoded = fallback
        return [
            item(1, .you(text: "Find a ferry for two on Friday", files: [], voice: false)),
            card(2, choice("How many seats?", ["1 seat", "2 seats"]), folded: Folded(text: "You picked 2 seats", ending: .done)),
            card(3, choice("Which ferry should I hold?", ["9:20 fast", "9:45 slow", "Neither"])),
            card(4, .ask(ask: ask)),
            capped,
        ]
    }

    static let researcherTurn = TurnState(
        text: "", state: "limited", note: "Friday 9:00", context: nil, capabilities: nil, effort: nil, policy: nil)
}

extension Fixtures {
    static var plannerItems: [ChatItem] {
        let page = ChatFile(
            name: "1-0-friday.html", title: "Friday plan", kind: .page, badge: "Page", about: "2 KB", saveAs: "Friday plan.html")
        return [
            item(1, .you(text: "Put Friday on one page", files: [], voice: false)),
            item(2, .agent(text: "Here it is. The ferry leaves at **9:20**.")),
            item(3, .file(file: page)),
        ]
    }

    static let page = """
        <style>body{font:17px/1.4 -apple-system;margin:28px;color:#1c2733}h1{font:700 27px Georgia}
        p{border-top:1px solid #ddd;padding:12px 0;margin:0}</style><h1>Friday at Island Bay</h1>
        <p><b>9:20</b> Fast ferry, City Pier</p><p><b>10:15</b> Breakfast by the jetty</p>
        <p><a href="https://example.com">Lighthouse walk</a></p>
        """
}

/// Answers from the fixtures: Sessions and the two chats are fixed; Wave 7 panel and settings changes are kept in memory.
public final class FixtureService: ChatService, @unchecked Sendable {
    internal let store = FixtureStore()
    public init() {}

    public func sessions() async throws -> Sessions {
        var home = Fixtures.sessions
        settle(&home)
        home.rows = store.with { $0.groups } + home.rows
        return home
    }

    public func page(thread: String, around: UInt64?, before: UInt32) async throws -> ThreadPage {
        if thread == Fixtures.trip.id { return Fixtures.tripPage }
        let working = thread == "t-analyst"
        let items: [ChatItem] =
            switch thread {
            case "t-analyst": Fixtures.analystItems
            case "t-researcher": Fixtures.researcherItems
            case "t-planner": Fixtures.plannerItems
            default: []
            }
        return ThreadPage(
            items: items, skippedBefore: 0, turn: working ? Fixtures.analystTurn : thread == "t-researcher" ? Fixtures.researcherTurn : .idle,
            queue: working ? Fixtures.queued : [], pending: nil, cursor: "", asks: [], taking: nil)
    }

    public func start(persona: String, agent: String, text: String, randomId: String, files: [Attachment]) async throws -> String {
        "t-\(persona)"
    }

    public func send(thread: String, text: String, randomId: String, files: [Attachment]) async throws -> ChatItem {
        Fixtures.item(99, .you(text: text, files: files.map(\.name), voice: false))
    }

    public func say(thread: String, text: String, randomId: String, queue: Bool) async throws {}

    public func file(thread: String, name: String) async throws -> Data { Data(Fixtures.page.utf8) }

    public func speechCatalog() async throws -> SpeechCatalog {
        SpeechCatalog(
            defaultModel: "openai_whisper-large-v3-v20240930_626MB",
            pauseMs: 900,
            models: [
                SpeechVariant(
                    name: "openai_whisper-large-v3-v20240930_626MB",
                    repo: "argmaxinc/whisperkit-coreml",
                    label: "Whisper large v3 turbo",
                    megabytes: 626,
                    note: nil
                )
            ],
            voices: [
                TtsVoice(
                    id: "kokoro-af_heart", engine: .kokoro, label: "Kokoro Heart",
                    language: "en", megabytes: 82, note: nil),
                TtsVoice(
                    id: "system", engine: .system, label: "Apple System",
                    language: "en", megabytes: 0, note: nil),
            ],
            defaultVoice: "kokoro-af_heart",
            broken: nil
        )
    }

    public func queue(thread: String, text: String, randomId: String, files: [Attachment]) async throws -> [QueuedMessage] {
        Fixtures.queued
    }

    public var serverURL: URL? { nil }

    public func unqueue(thread: String, randomId: String) async throws -> [QueuedMessage] { [] }
    public func sendNow(thread: String, randomId: String) async throws -> [QueuedMessage] { [] }
    public func stop(thread: String) async throws {}
    public func passkeyChallenge() async throws -> Challenge { Challenge(challenge: "", ids: []) }
    public func registerPasskey(passkey: NewPasskey) async throws {}
    public func answer(thread: String, item: UInt64, option: String, value: String?, passkey: Assertion?) async throws {}
    public func act(thread: String, item: UInt64, answer: CardAnswer) async throws {}
    public func react(thread: String, item: UInt64, emoji: String, on: Bool) async throws {}
    public func moveChat(thread: String, bot: String?, what: ChatMove) async throws {
        change(thread) { group in
            switch what {
            case .rename(let name): group.title = name
            case .mute(let on): group.about.muted = on
            default: break
            }
        }
    }
    public func retry(thread: String) async throws {}
    public func markRead(thread: String, item: UInt64) async throws {}
    public func pickModel(thread: String, model: String, effort: String?) async throws -> ChatItem {
        let m = model.isEmpty ? "default" : model
        let e = effort.map { $0.isEmpty ? "default" : $0 } ?? "kept"
        return Fixtures.item(100, .note(text: "model \(m) · effort \(e) from the next start"))
    }
    public func events(threadId: String, since: String, listener: EventListener) throws -> Subscription { Quiet(noHandle: .init()) }
    public func homeChanges(listener: EventListener) throws -> Subscription { Quiet(noHandle: .init()) }
}

/// A stream that is up and says nothing.
private final class Quiet: Subscription, @unchecked Sendable {
    override func cancel() {}
}

/// Finds words in the fixture chats.
extension FixtureService: SearchService {
    func searchMessages(query: String, thread: String?) async throws -> [MessageHit] {
        var hits: [MessageHit] = []
        for chat in Fixtures.sessions.rows.map(\.id) where thread == nil || thread == chat {
            for line in try await lines(chat) {
                guard let found = line.text.range(of: query, options: .caseInsensitive) else { continue }
                let parts = [
                    SearchPart(text: String(line.text[..<found.lowerBound]), marked: false),
                    SearchPart(text: String(line.text[found]), marked: true),
                    SearchPart(text: String(line.text[found.upperBound...]), marked: false),
                ]
                hits.append(
                    MessageHit(thread: chat, item: line.id, at: line.at, who: line.who, parts: parts.filter { !$0.text.isEmpty }))
            }
        }
        return hits
    }

    func messageContext(thread: String, item: UInt64) async throws -> [HistoryLine] { try await lines(thread) }

    private func lines(_ thread: String) async throws -> [HistoryLine] {
        try await page(thread: thread, around: nil, before: 0).items.compactMap { item in
            switch item.body {
            case .you(let text, _, _): HistoryLine(id: item.id, who: "owner", text: text, at: item.at)
            case .agent(let text): HistoryLine(id: item.id, who: "reply", text: text, at: item.at)
            default: nil
            }
        }
    }
}
