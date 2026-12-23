// Researcher's cards (`docs/design/v1` chat-card, chat-cards-more), and the service the fixtures answer from.
import CooeeFFI
import Foundation

extension Fixtures {
    static func option(_ id: String, _ label: String, _ kind: String, faceId: Bool = false) -> AskOption {
        AskOption(id: id, label: label, kind: kind, faceId: faceId)
    }

    static func ask(_ kind: AskKind, _ item: UInt64, _ title: String, _ detail: String, _ options: [AskOption])
        -> AskCard
    {
        AskCard(
            kind: kind, item: item, title: title, detail: detail, options: options, waits: true, picked: nil,
            status: nil, failed: false, said: nil, folder: nil, why: nil, paths: [], sentence: nil, outside: false)
    }

    public static var researcherItems: [ChatItem] {
        let allow = ask(
            .approval, 2, "Allow fetch sec.gov?", "fetch https://www.sec.gov/cgi-bin/browse-edgar?company=kestrel",
            [option("allow", "Allow once", "allow_once"), option("always", "Always for sec.gov", "allow_always"),
             option("deny", "Deny", "reject_once")])
        let config = ask(
            .config, 3, "EDGAR settings", "User agent = cooee research\nRate = 5 / s",
            [option("approve", "Save", "allow_once", faceId: true), option("deny", "Discard", "reject_once")])
        let secret = ask(.secret, 4, "EDGAR_API_KEY", "EDGAR_API_KEY", [option("approve", "Send to plugin", "allow_once", faceId: true)])
        var run = ask(
            .run, 5, "Install EDGAR's Python deps", "uv pip install -r edgar/requirements.txt",
            [option("approve", "Approve", "allow_once", faceId: true), option("deny", "Deny", "reject_once")])
        run.folder = "~/research"
        run.paths = ["~/research/.venv"]
        run.why = "touches ~/research/.venv only, no network after"
        let choice = CardView.choice(
            question: "Which quarters should I compare?",
            options: [CardOption(value: "3", label: "Last three"), CardOption(value: "8", label: "Last two years")],
            recommended: "3", other: "Something else…", answered: nil)
        return [
            item(1, .you(text: "Pull Kestrel's last three 10-Q filings and summarise the revenue lines.", files: [], voice: false)),
            item(2, .agent(text: "I need the web to reach EDGAR. Three things first:")),
            item(3, .card(card: .ask(ask: allow))),
            item(4, .card(card: .ask(ask: config))),
            item(5, .card(card: .ask(ask: secret))),
            item(6, .card(card: .ask(ask: run))),
            item(7, .card(card: choice)),
        ]
    }

    public static var chartItem: ChatItem {
        item(8, .card(card: .chart(
            title: "Revenue by quarter", kind: .bar, x: ["Q1", "Q2", "Q3"],
            series: [ChartSeries(name: "Revenue $M", values: [3.5, 3.66, 4.1])])))
    }
}

/// Answers from the fixtures: Sessions and the two chats are fixed; Wave 7 panel and settings changes are kept in memory.
public final class FixtureService: ChatService, @unchecked Sendable {
    internal let store = FixtureStore()
    public init() {}

    struct Unavailable: Error {}

    public func sessions() async throws -> Sessions { Fixtures.sessions }

    public func page(thread: String, around: UInt64?, before: UInt32) async throws -> ThreadPage {
        let working = thread == "t-analyst"
        let items = working ? Fixtures.analystItems : thread == "t-researcher" ? Fixtures.researcherItems : []
        return ThreadPage(
            items: items, skippedBefore: 0, turn: working ? Fixtures.analystTurn : .idle,
            queue: working ? Fixtures.queued : [], pending: nil, cursor: "")
    }

    public func start(persona: String, agent: String, text: String, randomId: String, files: [Attachment]) async throws -> String {
        "t-\(persona)"
    }

    public func send(thread: String, text: String, randomId: String, files: [Attachment]) async throws -> ChatItem {
        Fixtures.item(99, .you(text: text, files: files.map(\.name), voice: false))
    }

    public func say(thread: String, text: String, randomId: String, queue: Bool) async throws {}

    public func file(thread: String, name: String) async throws -> Data { Data() }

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
    public func markRead(thread: String, item: UInt64) async throws {}
    public func pickModel(thread: String, model: String, effort: String?) async throws -> ChatItem {
        let m = model.isEmpty ? "default" : model
        let e = effort.map { $0.isEmpty ? "default" : $0 } ?? "kept"
        return Fixtures.item(100, .note(text: "model \(m) · effort \(e) from the next start"))
    }
    public func events(threadId: String, since: String, listener: EventListener) throws -> Subscription {
        throw Unavailable()
    }
    public func homeChanges(listener: EventListener) throws -> Subscription { throw Unavailable() }
}
