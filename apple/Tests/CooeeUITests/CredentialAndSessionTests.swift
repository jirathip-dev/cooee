// Tests for Keychain credential storage, env/saved token isolation, 401 unpairing, refresh/unpair race safety,
// and deferred NewChatSheet opening with stable retry ids.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

private final class InMemoryCredentialStore: CredentialStore, @unchecked Sendable {
    private let lock = NSLock()
    private var stored: StoredServer?

    init(_ initial: StoredServer? = nil) { stored = initial }

    var current: StoredServer? { lock.withLock { stored } }

    func load() -> StoredServer? { lock.withLock { stored } }
    func save(_ server: StoredServer) { lock.withLock { stored = server } }
    func clear() { lock.withLock { stored = nil } }
}

@MainActor private final class TestLatch {
    private var opened = false
    private var waiter: CheckedContinuation<Void, Never>?

    func signal() {
        opened = true
        waiter?.resume()
        waiter = nil
    }

    func wait() async {
        if opened { return }
        await withCheckedContinuation { waiter = $0 }
    }
}

private final class ControlledService: ChatService, @unchecked Sendable {
    var serverURL: URL? { nil }
    var sessionsError: Error?
    var pauseSessions: (@Sendable () async throws -> Void)?
    var startFails = false
    var startRandomIds: [String] = []

    func sessions() async throws -> Sessions {
        if let pauseSessions { try await pauseSessions() }
        if let sessionsError { throw sessionsError }
        return Fixtures.sessions
    }
    func page(thread: String, around: UInt64?, before: UInt32) async throws -> ThreadPage {
        try await FixtureService().page(thread: thread, around: around, before: before)
    }
    func start(persona: String, agent: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws
        -> String
    {
        startRandomIds.append(randomId)
        if startFails { throw FfiError.Network(why: "timeout", offline: false) }
        return "t-deferred"
    }
    func send(thread: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws -> ChatItem {
        Fixtures.item(1, .you(text: text, files: [], voice: false))
    }
    func say(thread: String, text: String, randomId: String, queue: Bool) async throws {}
    func file(thread: String, name: String) async throws -> Data { Data() }
    func speechCatalog() async throws -> SpeechCatalog { try await FixtureService().speechCatalog() }
    func queue(thread: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws -> [QueuedMessage] { [] }
    func unqueue(thread: String, randomId: String) async throws -> [QueuedMessage] { [] }
    func sendNow(thread: String, randomId: String) async throws -> [QueuedMessage] { [] }
    func stop(thread: String) async throws {}
    func passkeyChallenge() async throws -> Challenge { Challenge(challenge: "", ids: []) }
    func registerPasskey(passkey: NewPasskey) async throws {}
    func answer(thread: String, item: UInt64, option: String, value: String?, passkey: Assertion?) async throws {}
    func markRead(thread: String, item: UInt64) async throws {}
    func events(threadId: String, since: String, listener: EventListener) throws -> Subscription {
        throw FfiError.Local(why: "unused")
    }
    func homeChanges(listener: EventListener) throws -> Subscription {
        throw FfiError.Local(why: "unused")
    }
}

@MainActor @Test func pairingSavesCredentialsToStoreNotUserDefaultsAndUnpairClearsThem() async {
    UserDefaults.standard.removeObject(forKey: "server")
    UserDefaults.standard.removeObject(forKey: "token")

    let store = InMemoryCredentialStore()
    let app = AppModel.launch(arguments: [], environment: [:], credentials: store, device: "Mac")
    #expect(!app.isPaired)

    app.pair(url: "http://127.0.0.1:4747", token: "tok-secret")
    #expect(app.isPaired)
    #expect(store.current == StoredServer(url: "http://127.0.0.1:4747", token: "tok-secret"))
    #expect(UserDefaults.standard.string(forKey: "token") == nil)
    #expect(UserDefaults.standard.string(forKey: "server") == nil)

    // Relaunch reads back the paired server + token from the store.
    let relaunched = AppModel.launch(arguments: [], environment: [:], credentials: store, device: "Mac")
    let client = relaunched.service as? CooeeClient
    #expect(client?.server() == Server(url: "http://127.0.0.1:4747", token: "tok-secret"))

    relaunched.unpair()
    #expect(!relaunched.isPaired)
    #expect(store.current == nil)

    // Purging legacy UserDefaults wipes leftover plaintext entries.
    let suite = UserDefaults(suiteName: "dev.cooee.test.purge.\(UUID().uuidString)")!
    suite.set("http://127.0.0.1:4747", forKey: "server")
    suite.set("legacy-secret", forKey: "token")
    ServerKeychain.purgeLegacyDefaults(suite)
    #expect(suite.string(forKey: "server") == nil && suite.string(forKey: "token") == nil)
}

@MainActor @Test func launchIsolatesSavedTokenPerServerAndTreatsEmptyEnvAsMissing() {
    // Different COOEE_SERVER must never receive the saved token belonging to another server.
    let other = AppModel.launch(
        arguments: [],
        environment: ["COOEE_SERVER": "http://127.0.0.1:5000"],
        savedURL: "http://127.0.0.1:4747",
        savedToken: "tok-old",
        device: "Mac"
    )
    let otherClient = other.service as? CooeeClient
    #expect(otherClient?.server() == Server(url: "http://127.0.0.1:5000", token: nil))

    // Empty env vars fall back to the saved server and its saved token.
    let emptyEnv = AppModel.launch(
        arguments: [],
        environment: ["COOEE_SERVER": "", "COOEE_TOKEN": "   "],
        savedURL: "http://127.0.0.1:4747",
        savedToken: "tok-saved",
        device: "Mac"
    )
    let savedClient = emptyEnv.service as? CooeeClient
    #expect(savedClient?.server() == Server(url: "http://127.0.0.1:4747", token: "tok-saved"))

    // Bad URL reports an invalid address error rather than claiming a failed network connection.
    let bad = AppModel.launch(
        arguments: [], environment: ["COOEE_SERVER": "ftp://bad"], savedURL: nil, savedToken: nil, device: "Mac")
    #expect(!bad.isPaired && bad.problem?.contains("isn't valid") == true)
}

@MainActor @Test func unauthorized401OnRefreshUnpairsAndClearsCredentials() async {
    let service = ControlledService()
    service.sessionsError = FfiError.Http(status: 401, text: "Unauthorized")
    var cleared = false
    let app = AppModel(service: service)
    app.onCredentialsChange = { url, token in
        if url == nil && token == nil { cleared = true }
    }

    await app.refresh()
    #expect(!app.isPaired)
    #expect(app.sessions.rows.isEmpty)
    #expect(cleared)
}

@MainActor @Test func staleRefreshAfterUnpairDoesNotRepopulateSessions() async {
    let service = ControlledService()
    let arrived = TestLatch()
    let release = TestLatch()
    service.pauseSessions = {
        await MainActor.run { arrived.signal() }
        await release.wait()
    }
    let app = AppModel(service: service)
    let refreshing = Task { await app.refresh() }
    await arrived.wait()
    app.unpair()
    release.signal()
    await refreshing.value

    #expect(!app.isPaired)
    #expect(app.sessions.rows.isEmpty)
}

@MainActor @Test func deferredNewChatWaitsForSheetDismissalAndReusesRandomIdOnRetry() async {
    let service = ControlledService()
    service.startFails = true
    let app = AppModel(service: service)
    app.newChat = Fixtures.planner

    #expect(await app.start(with: Fixtures.planner, saying: "Plan", randomId: "stable-1", deferOpen: true) == false)
    #expect(app.newChat == Fixtures.planner && app.chat == nil)

    service.startFails = false
    #expect(await app.start(with: Fixtures.planner, saying: "Plan", randomId: "stable-1", deferOpen: true) == true)
    #expect(service.startRandomIds == ["stable-1", "stable-1"])
    #expect(app.newChat == nil && app.chat == nil)

    app.openPendingChat()
    #expect(app.chat?.id == "t-deferred")
}
