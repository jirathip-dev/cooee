// Regression tests for issue #68: pairing another server while already paired must leave nothing of the old one
// behind, exactly as unpairing does: no open or queued chat, no panel, no live stream, call or recording.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

/// Records which threads were subscribed to and which of those streams were cancelled.
private final class StreamLog: @unchecked Sendable {
    private let lock = NSLock()
    private var subscribed: [String] = []
    private var cancelled: [String] = []

    var opened: [String] { lock.withLock { subscribed } }
    var closed: [String] { lock.withLock { cancelled } }

    func subscribe(_ thread: String) -> Subscription {
        lock.withLock { subscribed.append(thread) }
        return LoggedSubscription(thread: thread, log: self)
    }

    fileprivate func cancel(_ thread: String) { lock.withLock { cancelled.append(thread) } }
}

private final class LoggedSubscription: Subscription, @unchecked Sendable {
    private let thread: String
    private let log: StreamLog

    init(thread: String, log: StreamLog) {
        self.thread = thread
        self.log = log
        super.init(noHandle: NoHandle())
    }

    required init(unsafeFromHandle handle: UInt64) { fatalError("a logged subscription has no Rust handle") }

    override func cancel() { log.cancel(thread) }
}

private enum Leaving: CaseIterable {
    case pairingAnother, unpairing

    @MainActor func leave(_ app: AppModel) {
        switch self {
        case .pairingAnother: app.pair(url: "http://127.0.0.1:1", token: "tok-new")
        case .unpairing: app.unpair()
        }
    }
}

/// An app paired to a service that records its chat streams, with Home already loaded.
@MainActor private func pairedApp() -> (AppModel, FakeService, StreamLog) {
    let log = StreamLog()
    let service = FakeService()
    service.subscribe = log.subscribe
    let app = AppModel(service: service)
    app.sessions = Fixtures.sessions
    return (app, service, log)
}

@MainActor @Test(arguments: Leaving.allCases)
private func leavingAServerClosesItsChatsAndPanel(_ leaving: Leaving) async throws {
    let (app, service, log) = pairedApp()
    app.open(try #require(app.sessions.rows.first { $0.id == "t-analyst" }))
    let old = try #require(app.chat)
    await old.open()
    app.showPanel = true
    let panel = app.panelModel(for: "analyst", threadId: old.id)
    #expect(await app.start(with: Fixtures.planner, saying: "Plan", deferOpen: true))
    app.newChat = Fixtures.planner
    #expect(old.hasStreamSubscription && log.opened == ["t-analyst"] && log.closed.isEmpty)

    leaving.leave(app)

    #expect(app.service !== service)
    #expect(app.isPaired == (leaving == .pairingAnother))
    #expect(app.chat == nil && app.newChat == nil && !app.showPanel)
    #expect(app.panelModel(for: "analyst", threadId: nil) !== panel)
    #expect(!old.hasStreamSubscription && log.closed == log.opened)

    // The chat queued on the old server is gone too: the sheet's dismissal has nothing left to open.
    app.openPendingChat()
    #expect(app.chat == nil && log.opened == ["t-analyst"])
}

@MainActor @Test func pairingAnotherServerHangsUpTheOldChatsCall() async {
    let (app, service, _) = pairedApp()
    let audio = FakeCallAudio()
    let old = ChatModel(
        id: "t-analyst", title: "Analyst", persona: nil, service: service, call: CallModel(audio: audio))
    app.chat = old
    await old.startCall()
    #expect(old.call.active)

    app.pair(url: "http://127.0.0.1:1", token: "tok-new")

    #expect(!old.call.active)
    await waitUntil { audio.stopped }
    #expect(audio.stopped)
}

@MainActor @Test func aPageStillLoadingFromTheOldServerNeverSubscribes() async {
    let (app, service, log) = pairedApp()
    let (arrivals, arrived) = AsyncStream.makeStream(of: Void.self)
    let (releases, release) = AsyncStream.makeStream(of: Void.self)
    service.pausePage = {
        arrived.finish()
        for await _ in releases {}
    }
    app.open(app.sessions.rows[0])
    let old = app.chat
    let opening = Task { await old?.open() }
    for await _ in arrivals {}

    app.pair(url: "http://127.0.0.1:1", token: "tok-new")
    release.finish()
    await opening.value

    #expect(old?.hasStreamSubscription == false && log.opened.isEmpty)
}

@MainActor @Test func aRefusedAddressKeepsTheCurrentServersChatOpen() async throws {
    let (app, service, log) = pairedApp()
    app.open(app.sessions.rows[0])
    let chat = try #require(app.chat)
    await chat.open()
    app.showPanel = true

    app.pair(url: "ftp://bad", token: "tok-new")

    #expect(app.problem != nil && app.service === service)
    #expect(app.chat === chat && app.showPanel)
    #expect(chat.hasStreamSubscription && log.closed.isEmpty)
}
