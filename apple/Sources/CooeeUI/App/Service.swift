// What the models ask of the server: the Rust client's calls (`CooeeClient`), behind a protocol so tests and the
// fixtures stand in for it.
import CooeeFFI
import Foundation

public protocol ChatService: AnyObject, Sendable {
    var serverURL: URL? { get }
    func sessions() async throws -> Sessions
    func page(thread: String, around: UInt64?, before: UInt32) async throws -> ThreadPage
    func start(persona: String, agent: String, text: String, randomId: String, files: [Attachment]) async throws -> String
    func send(thread: String, text: String, randomId: String, files: [Attachment]) async throws -> ChatItem
    func say(thread: String, text: String, randomId: String, queue: Bool) async throws
    func file(thread: String, name: String) async throws -> Data
    func speechCatalog() async throws -> SpeechCatalog
    func queue(thread: String, text: String, randomId: String, files: [Attachment]) async throws -> [QueuedMessage]
    func unqueue(thread: String, randomId: String) async throws -> [QueuedMessage]
    func sendNow(thread: String, randomId: String) async throws -> [QueuedMessage]
    func stop(thread: String) async throws
    func passkeyChallenge() async throws -> Challenge
    func registerPasskey(passkey: NewPasskey) async throws
    func answer(thread: String, item: UInt64, option: String, value: String?, passkey: Assertion?) async throws
    func act(thread: String, item: UInt64, answer: CardAnswer) async throws
    func retry(thread: String) async throws
    func react(thread: String, item: UInt64, emoji: String, on: Bool) async throws
    func moveChat(thread: String, bot: String?, what: ChatMove) async throws
    func markRead(thread: String, item: UInt64) async throws
    func pickModel(thread: String, model: String, effort: String?) async throws -> ChatItem
    func events(threadId: String, since: String, listener: EventListener) throws -> Subscription
    func homeChanges(listener: EventListener) throws -> Subscription
}

extension CooeeClient: ChatService {
    public var serverURL: URL? { URL(string: server().url) }
}

/// A message's key: a send again with it adopts the first.
internal func randomID() -> String { UUID().uuidString.lowercased() }

extension TurnState {
    internal static let idle = TurnState(
        text: "", state: "", note: nil, context: nil, capabilities: nil, effort: nil, policy: nil)

    /// The agent is on a turn.
    public var working: Bool { state == "working" || state == "connecting" }

    /// The turn's reply is still being written, even while it waits on an approval.
    internal var replying: Bool { working || state == "blocked" }
}
