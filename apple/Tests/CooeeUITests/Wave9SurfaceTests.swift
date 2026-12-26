// Comprehensive tests for Wave 9 Apple Native Surfaces:
// GlanceCache, SurfaceRoute, PushAnswer, Mac Menu Bar, Global Quick Composer & Hold-to-Talk,
// Share Extension, App Intents, Alternate 3D Bird App Icons,
// and macOS still-render verification across all native surface views.
import CooeeFFI
import CoreGraphics
import Foundation
import SwiftUI
import Testing
import UserNotifications

@testable import CooeeUI

// MARK: - Recording Surface Service Stub

final class RecordingSurfaceService: GlanceService, PushService, @unchecked Sendable {
    private let base = FixtureService()
    private let lock = NSLock()
    private var _answers: [(thread: String, item: UInt64, option: String, value: String?)] = []
    private var _stops: [String] = []
    private var _sent: [(thread: String, text: String, files: Int)] = []
    private var _created: [(persona: String, text: String, files: Int)] = []
    private var _apnsRegistered: [String] = []
    private var _apnsUnregistered: [String] = []
    private var _activityRegistered: [(token: String, activity: String?)] = []
    private var _activityRemoved = 0
    var failSend = false
    var unreachable = false
    var hold: (@Sendable () async -> Void)?
    var endpoints = ["apns:sandbox:tok"]
    /// Holds back an answer the server has already read.
    var endpointsOnTheirWay: (@Sendable () async -> Void)?

    var answers: [(thread: String, item: UInt64, option: String, value: String?)] { lock.withLock { _answers } }
    var stops: [String] { lock.withLock { _stops } }
    var sent: [(thread: String, text: String, files: Int)] { lock.withLock { _sent } }
    var created: [(persona: String, text: String, files: Int)] { lock.withLock { _created } }
    var apnsRegistered: [String] { lock.withLock { _apnsRegistered } }
    var apnsUnregistered: [String] { lock.withLock { _apnsUnregistered } }
    var activityRemoved: Int { lock.withLock { _activityRemoved } }
    var activityRegistered: [(token: String, activity: String?)] { lock.withLock { _activityRegistered } }

    var serverURL: URL? { base.serverURL }
    func sessions() async throws -> Sessions { try await base.sessions() }
    func page(thread: String, around: UInt64?, before: UInt32) async throws -> ThreadPage {
        try await base.page(thread: thread, around: around, before: before)
    }
    func start(persona: String, agent: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws -> String {
        if failSend { throw NSError(domain: "test", code: 500) }
        lock.withLock { _created.append((persona, text, files.count)) }
        return try await base.start(persona: persona, agent: agent, text: text, randomId: randomId, files: files)
    }
    func send(thread: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws -> ChatItem {
        if failSend { throw NSError(domain: "test", code: 500) }
        lock.withLock { _sent.append((thread, text, files.count)) }
        return try await base.send(thread: thread, text: text, randomId: randomId, files: files)
    }
    func say(thread: String, text: String, randomId: String, queue: Bool) async throws {
        try await base.say(thread: thread, text: text, randomId: randomId, queue: queue)
    }
    func file(thread: String, name: String) async throws -> Data {
        try await base.file(thread: thread, name: name)
    }
    func speechCatalog() async throws -> SpeechCatalog { try await base.speechCatalog() }
    func queue(thread: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws -> [QueuedMessage] {
        try await base.queue(thread: thread, text: text, randomId: randomId, files: files)
    }
    func unqueue(thread: String, randomId: String) async throws -> [QueuedMessage] {
        try await base.unqueue(thread: thread, randomId: randomId)
    }
    func sendNow(thread: String, randomId: String) async throws -> [QueuedMessage] {
        try await base.sendNow(thread: thread, randomId: randomId)
    }
    func stop(thread: String) async throws {
        lock.withLock { _stops.append(thread) }
        try await base.stop(thread: thread)
    }
    func passkeyChallenge() async throws -> Challenge { try await base.passkeyChallenge() }
    func registerPasskey(passkey: NewPasskey) async throws { try await base.registerPasskey(passkey: passkey) }
    func answer(thread: String, item: UInt64, option: String, value: String?, passkey: Assertion?) async throws {
        if failSend { throw NSError(domain: "test", code: 500) }
        lock.withLock { _answers.append((thread, item, option, value)) }
        try await base.answer(thread: thread, item: item, option: option, value: value, passkey: passkey)
    }
    func act(thread: String, item: UInt64, answer: CardAnswer) async throws {}
    func react(thread: String, item: UInt64, emoji: String, on: Bool) async throws {}
    func moveChat(thread: String, bot: String?, what: ChatMove) async throws {}
    func retry(thread: String) async throws {}
    func markRead(thread: String, item: UInt64) async throws { try await base.markRead(thread: thread, item: item) }
    func pickModel(thread: String, model: String, effort: String?) async throws -> ChatItem {
        try await base.pickModel(thread: thread, model: model, effort: effort)
    }
    func events(threadId: String, since: String, listener: EventListener) throws -> Subscription {
        try base.events(threadId: threadId, since: since, listener: listener)
    }
    func homeChanges(listener: EventListener) throws -> Subscription { try base.homeChanges(listener: listener) }

    func glance() async throws -> GlanceOverview { try await base.glance() }
    func registerApns(token: String, env: ApnsEnvironment?) async throws -> String {
        if unreachable { throw NSError(domain: "test", code: -1004) }
        lock.withLock { _apnsRegistered.append(token) }
        return "registered"
    }
    func unregisterApns(token: String, env: ApnsEnvironment?) async throws -> String {
        if unreachable { throw NSError(domain: "test", code: -1004) }
        lock.withLock { _apnsUnregistered.append(token) }
        return "removed"
    }
    func registerActivity(token: String, activity: String?, env: ApnsEnvironment?) async throws -> String {
        if unreachable { throw NSError(domain: "test", code: -1004) }
        lock.withLock { _activityRegistered.append((token, activity)) }
        return "registered"
    }
    func unregisterActivity() async throws -> String {
        await hold?()
        if unreachable { throw NSError(domain: "test", code: -1004) }
        lock.withLock { _activityRemoved += 1 }
        return "removed"
    }
    func pushEndpoints() async throws -> [String] {
        if unreachable { throw NSError(domain: "test", code: -1004) }
        let read = endpoints
        await endpointsOnTheirWay?()
        return read
    }
    func pushTest() async throws -> String { "sent" }
}

// MARK: - GlanceCache, Routes & Push Actions

@MainActor @Test func refreshCachesHomeOnlyInTheFolderTheAppGivesIt() async throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cooee-glance-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: dir) }
    let app = AppModel(service: FixtureService())
    #expect(app.glanceFolder == nil)
    await app.refresh()
    #expect(app.hasLoadedHome && !FileManager.default.fileExists(atPath: dir.path))

    app.glanceFolder = dir
    await app.refresh()
    let cached = try #require(GlanceCache.read(GlanceCache.file(in: dir)))
    #expect(cached.threads.map(\.thread) == app.sessions.rows.map(\.id))
}

@Test func glanceCacheRoundTripsAndOrdersShareRecipients() throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cooee-glance-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: dir) }

    let sample = Fixtures.sampleGlanceCache(now: 1_760_000_000_000)
    let file = GlanceCache.file(in: dir)
    try sample.write(file)
    let loaded = try #require(GlanceCache.read(file))
    #expect(loaded == sample)

    // Share order puts recent chats first (analyst, researcher, chief), then remaining personas.
    let order = loaded.shareOrder.map(\.id)
    #expect(order.first == "analyst")
    #expect(order.contains("chief"))
    #expect(Set(order).count == loaded.personas.count)

    // A named thread must be the persona's own; none is its latest.
    #expect(try loaded.place(of: "analyst", named: nil)?.thread == "t-analyst")
    #expect(try loaded.place(of: "researcher", named: "t-researcher")?.thread == "t-researcher")
    #expect(throws: SurfaceError.otherBot) { try loaded.place(of: "analyst", named: "t-researcher") }
    #expect(throws: SurfaceError.goneChat) { try loaded.place(of: "analyst", named: "t-gone") }

    // Since formatting
    #expect(Since.clock(1_000, 126_000) == "2:05")
    #expect(Since.wait(1_000, 181_000) == "3m")
    #expect(Since.wait(1_000, 7_201_000) == "2h")
}

@Test func surfaceRouteAndPushAnswerParsing() {
    let threadRoute = SurfaceRoute.thread("t/special 1")
    #expect(SurfaceRoute.parse(threadRoute.url) == threadRoute)

    let startRoute = SurfaceRoute.start("researcher")
    #expect(SurfaceRoute.parse(startRoute.url) == startRoute)

    let callRoute = SurfaceRoute.call("chief")
    #expect(SurfaceRoute.parse(callRoute.url) == callRoute)

    let connectorRoute = SurfaceRoute.connector(flow: "flow-notion")
    #expect(SurfaceRoute.parse(connectorRoute.url) == connectorRoute)
    #expect(SurfaceRoute.parse(URL(string: "cooee://connector?flow=flow-notion")!) == connectorRoute)
    #expect(SurfaceRoute.connectorFlow(from: URL(string: "cooee://connector?flow=flow-notion")!) == "flow-notion")
    #expect(SurfaceRoute.parse(URL(string: "cooee://connector")!) == nil)
    #expect(SurfaceRoute.parse(URL(string: "cooee://connector?flow=")!) == nil)

    #expect(SurfaceRoute.parse(URL(string: "https://example.com/thread/1")!) == nil)
    #expect(SurfaceRoute.parse(URL(string: "cooee://unknown/1")!) == nil)

    let allow = PushAnswer(action: "allow", thread: "t1", item: 42, text: nil)
    #expect(allow?.action == .allow)
    #expect(PushAnswer(action: "allow", thread: "t1", item: nil, text: nil) == nil)

    let say = PushAnswer(action: "say", thread: "t1", item: 42, text: "  try staging first  ")
    #expect(say?.action == .say("try staging first"))
    #expect(PushAnswer(action: "say", thread: "t1", item: 42, text: "   ") == nil)

    let reply = PushAnswer(action: "reply", thread: "t1", item: nil, text: "Sounds good")
    #expect(reply?.action == .reply("Sounds good"))
    #expect(PushAnswer(action: "reply", thread: "", item: nil, text: "Hi") == nil)
}

@MainActor @Test func connectorCallbackRouteOpensSettingsAndCompletesFlow() async throws {
    let service = FixtureService()
    let app = AppModel(service: service)
    await app.settings.connectors.load()
    await app.settings.connectors.add("notion")

    let callback = try #require(SurfaceRoute.parse(URL(string: "cooee://connector?flow=flow-notion")!))
    await app.handleRoute(callback)

    #expect(app.showSettings)
    #expect(app.settingsSection == .connectors)
    #expect(app.settings.connectors.attachAfterConnect == "notion")
    let notion = try #require(app.settings.connectors.data.connectors.first { $0.name == "notion" })
    #expect(connectorLine(connector: notion).signIn == nil)
}

/// Builds a `UNNotificationContent` shaped identically to `crates/cooee-server/src/push/apns.rs` (`build_apns_json`):
/// APNs puts the thread in `aps.thread-id` (`content.threadIdentifier`) and NEVER adds a `userInfo["thread"]` key.
private func makeServerPushContent(
    thread: String, item: UInt64, category: String?, ask: (thread: String, item: UInt64)? = nil
) throws -> UNNotificationContent {
    var aps: [String: Any] = [
        "alert": ["title": "Fix the build", "body": "needs you"],
        "thread-id": thread,
        "interruption-level": "time-sensitive",
        "sound": "default",
    ]
    if let category { aps["category"] = category }
    var raw: [String: Any] = ["aps": aps, "url": "/t/\(thread)", "item": item]
    if let ask { raw["ask"] = ["thread": ask.thread, "item": ask.item] }
    let json = try JSONSerialization.data(withJSONObject: raw)
    let userInfo = try #require(try JSONSerialization.jsonObject(with: json) as? [AnyHashable: Any])
    let content = UNMutableNotificationContent()
    content.threadIdentifier = thread
    content.userInfo = userInfo
    return content
}

@Test func serverShapedPushPayloadExtractsThreadPresentationAndActions() throws {
    let approval = try makeServerPushContent(thread: "t-researcher", item: 42, category: "approval")
    #expect(approval.userInfo["thread"] == nil)

    let extracted = try #require(PushPayload(content: approval))
    #expect(extracted.thread == "t-researcher")
    #expect(extracted.item == 42)

    // Foreground banner is suppressed for the active chat and shown otherwise.
    #expect(PushPayload.presentationOptions(for: approval, activeThread: "t-researcher") == [])
    #expect(PushPayload.presentationOptions(for: approval, activeThread: "t-analyst") == [.banner, .list, .sound])
    #expect(PushPayload.presentationOptions(for: approval, activeThread: nil) == [.banner, .list, .sound])

    // Default tap opens the thread; dismiss does nothing.
    #expect(
        PushPayload.resolve(
            actionIdentifier: UNNotificationDefaultActionIdentifier, content: approval, replyText: nil
        ) == .openThread("t-researcher")
    )
    #expect(
        PushPayload.resolve(
            actionIdentifier: UNNotificationDismissActionIdentifier, content: approval, replyText: nil
        ) == nil
    )

    // Inline approval actions extract thread from content.threadIdentifier and item from userInfo["item"].
    #expect(
        PushPayload.resolve(actionIdentifier: "allow", content: approval, replyText: nil)
            == .answer(try #require(PushAnswer(action: "allow", thread: "t-researcher", item: 42, text: nil)))
    )
    #expect(
        PushPayload.resolve(actionIdentifier: "deny", content: approval, replyText: nil)
            == .answer(try #require(PushAnswer(action: "deny", thread: "t-researcher", item: 42, text: nil)))
    )
    #expect(
        PushPayload.resolve(actionIdentifier: "say", content: approval, replyText: "  use a branch  ")
            == .answer(try #require(PushAnswer(action: "say", thread: "t-researcher", item: 42, text: "use a branch")))
    )

    // Reply category extracts thread from content.threadIdentifier and ignores item requirement.
    let reply = try makeServerPushContent(thread: "t-analyst", item: 7, category: "reply")
    #expect(
        PushPayload.resolve(actionIdentifier: "reply", content: reply, replyText: "Looks good")
            == .answer(try #require(PushAnswer(action: "reply", thread: "t-analyst", item: 7, text: "Looks good")))
    )

    // Empty threadIdentifier produces nil even when userInfo has an item.
    let empty = try makeServerPushContent(thread: "", item: 42, category: "approval")
    #expect(PushPayload(content: empty) == nil)
    #expect(PushPayload.resolve(actionIdentifier: "allow", content: empty, replyText: nil) == nil)
}

@MainActor @Test func aGroupsPushIsAnsweredOnTheBotsOwnCardAndOpensTheGroup() async throws {
    let service = RecordingSurfaceService()
    let app = AppModel(service: service)
    let push = try makeServerPushContent(
        thread: "room", item: 9, category: "approval", ask: (thread: "s1", item: 3))
    let resolve = { PushPayload.resolve(actionIdentifier: $0, content: push, replyText: "Use a branch") }
    #expect(resolve(UNNotificationDefaultActionIdentifier) == .openThread("room"))
    for action in ["allow", "deny", "say"] {
        guard case .answer(let answer) = resolve(action) else {
            Issue.record("No answer for \(action)")
            return
        }
        #expect(PushPayload.missed(answer).threadIdentifier == "room")
        await app.handlePushAnswer(answer)
    }
    #expect(service.answers.map(\.thread) == ["s1", "s1", "s1"])
    #expect(service.answers.map(\.item) == [3, 3, 3])
    #expect(service.answers.map(\.option) == ["allow", "deny", "say"])

    guard case .answer(let reply) = resolve("reply") else {
        Issue.record("No reply")
        return
    }
    #expect(reply.thread == "room" && reply.item == 9)
}

@MainActor @Test func handlePushAnswerForwardsExactServerOptions() async throws {
    let service = RecordingSurfaceService()
    let app = AppModel(service: service)

    let approval = try makeServerPushContent(thread: "t-researcher", item: 42, category: "approval")
    let reply = try makeServerPushContent(thread: "t-analyst", item: 7, category: "reply")

    guard case .answer(let sayAnswer) = PushPayload.resolve(
        actionIdentifier: "say", content: approval, replyText: "use a branch"
    ) else {
        Issue.record("Expected .say PushAnswer from server payload")
        return
    }
    await app.handlePushAnswer(sayAnswer)

    guard case .answer(let allowAnswer) = PushPayload.resolve(
        actionIdentifier: "allow", content: approval, replyText: nil
    ) else {
        Issue.record("Expected .allow PushAnswer from server payload")
        return
    }
    await app.handlePushAnswer(allowAnswer)

    guard case .answer(let denyAnswer) = PushPayload.resolve(
        actionIdentifier: "deny", content: approval, replyText: nil
    ) else {
        Issue.record("Expected .deny PushAnswer from server payload")
        return
    }
    await app.handlePushAnswer(denyAnswer)

    guard case .answer(let replyAnswer) = PushPayload.resolve(
        actionIdentifier: "reply", content: reply, replyText: "Looks good"
    ) else {
        Issue.record("Expected .reply PushAnswer from server payload")
        return
    }
    await app.handlePushAnswer(replyAnswer)

    #expect(service.answers.count == 3)
    #expect(service.answers[0].thread == "t-researcher")
    #expect(service.answers[0].item == 42)
    #expect(service.answers[0].option == "say")
    #expect(service.answers[0].value == "use a branch")

    #expect(service.answers[1].option == "allow")
    #expect(service.answers[1].value == nil)

    #expect(service.answers[2].option == "deny")
    #expect(service.answers[2].value == nil)

    #expect(service.sent.count == 1)
    #expect(service.sent[0].thread == "t-analyst")
    #expect(service.sent[0].text == "Looks good")
}

// MARK: - Share Extension Model

@MainActor @Test func shareModelHandlesUnpairedPickSendAndFailure() async throws {
    let runtime = SurfaceRuntime()
    let service = RecordingSurfaceService()
    let sampleCache = Fixtures.sampleGlanceCache()
    let link = SharedItem.link(URL(string: "https://example.com/report")!)

    // Unpaired state when server is missing.
    runtime.configure(cache: { sampleCache }, server: { nil }, service: { _ in service })
    let unpaired = ShareModel(item: link, runtime: runtime)
    unpaired.load()
    #expect(unpaired.loaded)
    #expect(!unpaired.isPaired)

    // Paired state: pick analyst, attach note, send into existing analyst thread.
    runtime.configure(
        cache: { sampleCache },
        server: { StoredServer(url: "http://127.0.0.1:4199", token: "tok") },
        service: { _ in service }
    )
    var didFinish = false
    let model = ShareModel(item: link, runtime: runtime, onDone: { didFinish = true })
    model.load()
    #expect(model.isPaired)
    let recipient = try #require(model.recipients.first)
    model.pick(recipient)
    model.note = "Summarize this"
    await model.send()
    #expect(didFinish)
    #expect(!model.deliveryFailed)
    #expect(service.sent.count == 1)
    #expect(service.sent.first?.text == "Summarize this https://example.com/report")

    // Failure keeps sheet open and marks deliveryFailed.
    service.failSend = true
    var failedFinish = false
    let failing = ShareModel(
        item: .file(name: "chart.png", bytes: Data([0x89, 0x50]), photo: true),
        runtime: runtime,
        onDone: { failedFinish = true }
    )
    failing.load()
    failing.pick(recipient)
    await failing.send()
    #expect(!failedFinish)
    #expect(failing.deliveryFailed)
}

// MARK: - Alternate 3D Bird App Icons & Push Endpoints

@MainActor @Test func appIconsAndPushWiring() async throws {
    #expect(AppIconChoice.allCases == [.galah, .cockatoo, .budgie, .wren])
    #expect(AppIconChoice.galah.alternateIconName == nil)
    #expect(AppIconChoice.cockatoo.alternateIconName == "BirdsCockatoo")
    #expect(AppIconChoice.budgie.alternateIconName == "BirdsBudgie")
    #expect(AppIconChoice.wren.alternateIconName == "BirdsWren")

    // AppModel APNs registration, test push, and icon selection callback.
    let service = RecordingSurfaceService()
    let app = AppModel(service: service)
    var applied: [AppIconChoice] = []
    app.icon.onChange = { applied.append($0) }
    app.icon.select(.cockatoo)
    #expect(applied == [.cockatoo])
    #expect(app.icon.choice == .cockatoo)

    await app.push.register(token: "deadbeef", env: .sandbox)
    #expect(service.apnsRegistered == ["deadbeef"])
    #expect(app.push.enabled)

    await app.push.registerActivity(token: "cafe01", activity: "act-1", env: .sandbox)
    #expect(service.activityRegistered.first?.token == "cafe01")
    #expect(service.activityRegistered.first?.activity == "act-1")

    await app.push.sendTest()
    #expect(app.push.status == "sent")

    await app.push.unregister(env: .sandbox)
    #expect(service.apnsUnregistered == ["deadbeef"])
    #expect(!app.push.enabled)
}

// MARK: - App Intents

@MainActor @Test func appIntentsQueryCacheAndDeliverWithoutFaceIdOnStop() async throws {
    let service = RecordingSurfaceService()
    let cache = Fixtures.sampleGlanceCache()
    SurfaceRuntime.shared.configure(
        cache: { cache },
        server: { StoredServer(url: "http://127.0.0.1:4199", token: "tok") },
        service: { _ in service }
    )
    defer { SurfaceRuntime.shared.reset() }

    let personas = try await PersonaQuery().suggestedEntities()
    #expect(personas.count == cache.personas.count)
    let matched = try await PersonaQuery().entities(matching: "ana")
    #expect(matched.first?.id == "analyst")

    let threads = try await ThreadQuery().suggestedEntities()
    #expect(!threads.isEmpty)

    // StopTurnIntent runs without auth and calls service.stop(thread:).
    let stopIntent = StopTurnIntent(thread: "t-analyst")
    _ = try await stopIntent.perform()
    #expect(service.stops == ["t-analyst"])

    // SendToThreadIntent.deliver posts into the persona's existing thread.
    let targetRow = cache.latest(of: "analyst")
    try await SendToThreadIntent.deliver(
        service: service, to: targetRow, personaId: "analyst", agent: "claude", text: "Run the weekly rollup"
    )
    #expect(service.sent.count == 1)
    #expect(service.sent.first?.thread == "t-analyst")
}

// MARK: - Still renders of the widget, Live Activity and share views (drawn on the Mac test host)

#if os(macOS)
    @MainActor
    private func renderSurface<V: View>(
        _ view: V, width: CGFloat, height: CGFloat, scheme: ColorScheme = .dark
    ) -> CGImage? {
        let look = Look(palette: .cooee(scheme), still: true)
        let framed = view
            .environment(\.look, look)
            .environment(\.colorScheme, scheme)
            .frame(width: width, height: height)
        let renderer = ImageRenderer(content: framed)
        renderer.scale = 1
        renderer.proposedSize = ProposedViewSize(width: width, height: height)
        return renderer.cgImage
    }

    private func activity(_ kind: String, _ row: CachedGlanceRow, _ cache: GlanceCache) -> SurfaceActivity {
        SurfaceActivity(
            ActivityShown(
                kind: kind, thread: row.thread, title: row.title, persona: row.persona, name: row.name,
                line: row.line, since: row.since, tools: Int(row.tools ?? 0)),
            personas: cache.personas, now: cache.glance.time)
    }

    @MainActor @Test func wave9NativeSurfaceViewsRenderCleanly() async throws {
        let cache = Fixtures.sampleGlanceCache(now: 1_760_000_000_000)
        let glance = SurfaceGlance(cache, now: 1_760_000_000_000)
        let runningRow = try #require(cache.glance.running.first)
        let askRow = try #require(cache.glance.asks.first)
        let runningActivity = activity("running", runningRow, cache)
        let askActivity = activity("ask", askRow, cache)

        let service = RecordingSurfaceService()
        let app = AppModel(service: service)
        await app.refresh()

        let runtime = SurfaceRuntime()
        runtime.configure(
            cache: { cache },
            server: { StoredServer(url: "http://127.0.0.1:4199", token: "tok") },
            service: { _ in service }
        )
        let shareModel = ShareModel(
            item: .link(URL(string: "https://example.com/spec")!),
            runtime: runtime
        )
        shareModel.load()

        for scheme in [ColorScheme.dark, ColorScheme.light] {
            #expect(renderSurface(LiveActivityCard(runningActivity), width: 360, height: 140, scheme: scheme) != nil)
            #expect(renderSurface(LiveActivityCard(askActivity), width: 360, height: 140, scheme: scheme) != nil)
            #expect(renderSurface(IslandExpanded(runningActivity), width: 360, height: 150, scheme: scheme) != nil)
            #expect(renderSurface(NeedsSmall(glance), width: 170, height: 170, scheme: scheme) != nil)
            #expect(renderSurface(RunningSmall(glance), width: 170, height: 170, scheme: scheme) != nil)
            #expect(renderSurface(GlanceLarge(glance), width: 360, height: 360, scheme: scheme) != nil)
            #expect(renderSurface(LockCircle(glance.needs.count), width: 64, height: 64, scheme: scheme) != nil)
            #expect(renderSurface(LockRect(glance.top), width: 170, height: 64, scheme: scheme) != nil)
            #expect(renderSurface(SendSnippetView(bird: Fixtures.analyst.bird, personaName: "Analyst", place: "Daily", text: "Run rollup"), width: 340, height: 110, scheme: scheme) != nil)
            #expect(renderSurface(ShareSheetView(model: shareModel), width: 380, height: 480, scheme: scheme) != nil)
        }
    }
#endif
