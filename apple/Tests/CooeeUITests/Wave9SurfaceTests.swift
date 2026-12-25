// Comprehensive tests for Wave 9 Apple Native Surfaces:
// GlanceCache, SurfaceRoute, PushAnswer, Mac Menu Bar, Global Quick Composer & Hold-to-Talk,
// Mac Notch Island + Lock Handoff, Share Extension, App Intents, Alternate 3D Bird App Icons,
// and macOS still-render verification across all native surface views.
import CooeeFFI
import CoreGraphics
import Foundation
import SwiftUI
import Testing
import UserNotifications

@testable import CooeeUI

// MARK: - Recording Surface Service Stub

private final class RecordingSurfaceService: SurfaceService, @unchecked Sendable {
    private let base = FixtureService()
    private let lock = NSLock()
    private var _islandPresence: [Bool] = []
    private var _answers: [(thread: String, item: UInt64, option: String, value: String?)] = []
    private var _stops: [String] = []
    private var _sent: [(thread: String, text: String, files: Int)] = []
    private var _created: [(persona: String, text: String, files: Int)] = []
    private var _apnsRegistered: [String] = []
    private var _apnsUnregistered: [String] = []
    private var _activityRegistered: [(token: String, activity: String?)] = []
    var failSend = false

    var islandPresence: [Bool] { lock.withLock { _islandPresence } }
    var answers: [(thread: String, item: UInt64, option: String, value: String?)] { lock.withLock { _answers } }
    var stops: [String] { lock.withLock { _stops } }
    var sent: [(thread: String, text: String, files: Int)] { lock.withLock { _sent } }
    var created: [(persona: String, text: String, files: Int)] { lock.withLock { _created } }
    var apnsRegistered: [String] { lock.withLock { _apnsRegistered } }
    var apnsUnregistered: [String] { lock.withLock { _apnsUnregistered } }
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
        lock.withLock { _answers.append((thread, item, option, value)) }
        try await base.answer(thread: thread, item: item, option: option, value: value, passkey: passkey)
    }
    func markRead(thread: String, item: UInt64) async throws { try await base.markRead(thread: thread, item: item) }
    func pickModel(thread: String, model: String, effort: String?) async throws -> ChatItem {
        try await base.pickModel(thread: thread, model: model, effort: effort)
    }
    func events(threadId: String, since: String, listener: EventListener) throws -> Subscription {
        try base.events(threadId: threadId, since: since, listener: listener)
    }
    func homeChanges(listener: EventListener) throws -> Subscription { try base.homeChanges(listener: listener) }

    func glance() async throws -> GlanceOverview { try await base.glance() }
    func island(present: Bool) async throws -> GlanceOverview {
        lock.withLock { _islandPresence.append(present) }
        return try await base.island(present: present)
    }
    func registerApns(token: String, env: ApnsEnvironment?) async throws -> String {
        lock.withLock { _apnsRegistered.append(token) }
        return "registered"
    }
    func unregisterApns(token: String, env: ApnsEnvironment?) async throws -> String {
        lock.withLock { _apnsUnregistered.append(token) }
        return "removed"
    }
    func registerActivity(token: String, activity: String?, env: ApnsEnvironment?) async throws -> String {
        lock.withLock { _activityRegistered.append((token, activity)) }
        return "registered"
    }
    func pushEndpoints() async throws -> [String] { ["apns:sandbox:tok"] }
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

    // place(of:named:) locates an explicit thread ID first, falling back to latest thread for persona.
    #expect(loaded.place(of: "analyst")?.thread == "t-analyst")
    #expect(loaded.place(of: "missing", named: "t-researcher")?.thread == "t-researcher")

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
    await app.settingsModel.loadConnectors()
    await app.settingsModel.addConnector("notion")

    let callback = try #require(SurfaceRoute.parse(URL(string: "cooee://connector?flow=flow-notion")!))
    await app.handleRoute(callback)

    #expect(app.showSettings)
    #expect(app.settingsSection == .connectors)
    #expect(app.settingsModel.attachAfterConnect == "notion")
    let notion = try #require(app.settingsModel.connectors.connectors.first { $0.name == "notion" })
    #expect(!notion.needsSignIn)
}

/// Builds a `UNNotificationContent` shaped identically to `crates/cooee-server/src/push/apns.rs` (`build_apns_json`):
/// APNs puts the thread in `aps.thread-id` (`content.threadIdentifier`) and NEVER adds a `userInfo["thread"]` key.
private func makeServerPushContent(thread: String, item: UInt64, category: String?) throws -> UNNotificationContent {
    var aps: [String: Any] = [
        "alert": ["title": "Fix the build", "body": "needs you"],
        "thread-id": thread,
        "interruption-level": "time-sensitive",
        "sound": "default",
    ]
    if let category { aps["category"] = category }
    let raw: [String: Any] = ["aps": aps, "url": "/t/\(thread)", "item": item]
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

// MARK: - Mac Notch Island State Machine, Hover Arming, Stale Guard & Lock Handoff

@Test func islandMachineTransitionsAndLockHandoff() {
    var machine = IslandMachine()
    #expect(machine.phase == .hidden)

    machine.on(.work(true))
    #expect(machine.phase == .compact)

    machine.on(.hoverIn)
    #expect(machine.phase == .expanded)

    machine.on(.hoverOut)
    #expect(machine.phase == .compact)

    machine.on(.approvalPending)
    #expect(machine.phase == .expanded)

    machine.on(.lock)
    #expect(machine.phase == .hidden)
    #expect(machine.locked)

    machine.on(.unlock)
    #expect(machine.phase == .compact)

    machine.on(.work(false))
    #expect(machine.phase == .hidden)
}

@MainActor @Test func notchIslandModelArmsGuardsStaleRequestsAndHandsOffOnLock() async throws {
    let service = RecordingSurfaceService()
    let model = NotchIslandModel(
        serviceProvider: { service },
        armingDelay: .milliseconds(25),
        pollInterval: .seconds(60)
    )
    model.updatePersonas([Fixtures.chief, Fixtures.analyst, Fixtures.researcher, Fixtures.planner, Fixtures.manager])

    let cache = Fixtures.sampleGlanceCache(now: 1_760_000_000_000)
    model.apply(cache.glance)

    // Newly pending approval expands on Needs you, initially unarmed for 25ms.
    #expect(model.machine.phase == .expanded)
    #expect(model.shownTab == .needs)
    #expect(!model.armed)

    // Unarmed clicks (even for a valid item) are refused before hover arming completes.
    await model.answer(thread: "t-researcher", item: 42, option: "allow")
    #expect(service.answers.isEmpty)

    // Await the arming task directly without sleeping or polling.
    await model.waitForArming()
    #expect(model.armed)

    // Once armed, stale item ID is rejected cleanly without hitting the service.
    await model.answer(thread: "t-researcher", item: 999_999, option: "allow")
    #expect(service.answers.isEmpty)

    // Valid option submits once.
    await model.answer(thread: "t-researcher", item: 42, option: "allow")
    #expect(service.answers.count == 1)
    #expect(service.answers.first?.option == "allow")

    // Locking the Mac hides the island and notifies the hub (`DELETE /island`) so iPhone takes over.
    model.setLocked(true)
    await model.waitForLockHandoff()
    #expect(model.machine.phase == .hidden)
    #expect(service.islandPresence.contains(false))
    model.stop()
}

// MARK: - Global Quick Composer & Hold-to-Talk

@Test func quickHotkeyMachineDistinguishesTapFromHoldToTalk() {
    var machine = QuickHotkeyMachine()
    let t0 = Date(timeIntervalSince1970: 1000)

    // Tap when closed -> opens composer and keeps it open on quick release.
    #expect(machine.keyDown(at: t0) == .openComposer)
    #expect(machine.isVisible)
    #expect(machine.keyUp(at: t0.addingTimeInterval(0.12)) == .none)
    #expect(machine.isVisible)

    // Second tap when already open -> closes composer on quick release.
    #expect(machine.keyDown(at: t0.addingTimeInterval(1.0)) == .none)
    #expect(machine.keyUp(at: t0.addingTimeInterval(1.1)) == .closeComposer)
    #expect(!machine.isVisible)

    // Hold past 350ms -> opens composer, begins hold-to-talk, ends on release.
    #expect(machine.keyDown(at: t0.addingTimeInterval(2.0)) == .openComposer)
    #expect(machine.holdTimerFired() == .beginHoldToTalk)
    #expect(machine.isHoldingToTalk)
    #expect(machine.keyUp(at: t0.addingTimeInterval(2.6)) == .endHoldToTalk)
    #expect(!machine.isHoldingToTalk)
    #expect(machine.isVisible)
}

@MainActor @Test func quickComposerCyclesPersonasAndSends() async throws {
    let service = RecordingSurfaceService()
    let app = AppModel(service: service)
    await app.refresh()

    let composer = app.makeQuickComposer()
    #expect(composer.selectedPersona?.chief == true)

    let initial = composer.selectedPersona?.id
    composer.selectNextPersona()
    #expect(composer.selectedPersona?.id != initial)

    composer.selectPersona("analyst")
    composer.text = "Check the latency chart"
    let sent = await composer.send()
    #expect(sent)
    #expect(service.sent.count == 1)
    #expect(service.sent.first?.thread == "t-analyst")
    #expect(service.sent.first?.text == "Check the latency chart")
    #expect(!composer.isVisible)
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

// MARK: - Alternate 3D Bird App Icons, Menu Bar & Push Endpoints

@MainActor @Test func appIconsMenuBarAndPushWiring() async throws {
    #expect(AppIconChoice.allCases == [.galah, .cockatoo, .budgie, .wren])
    #expect(AppIconChoice.galah.alternateIconName == nil)
    #expect(AppIconChoice.cockatoo.alternateIconName == "BirdsCockatoo")
    #expect(AppIconChoice.budgie.alternateIconName == "BirdsBudgie")
    #expect(AppIconChoice.wren.alternateIconName == "BirdsWren")

    // macOS squircle icon generator produces a valid RGBA image of requested dimensions.
    let srcCtx = try #require(CGContext(
        data: nil, width: 64, height: 64, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
    srcCtx.setFillColor(CGColor(red: 0.9, green: 0.4, blue: 0.5, alpha: 1))
    srcCtx.fill(CGRect(x: 0, y: 0, width: 64, height: 64))
    let src = try #require(srcCtx.makeImage())
    let macIcon = try #require(AppIconChoice.macGridImage(from: src, side: 256))
    #expect(macIcon.width == 256)
    #expect(macIcon.height == 256)

    // MenuBarGlance dot logic
    #expect(!MenuBarGlance(recent: [], needsYou: false, unreachable: false).showsDot)
    #expect(MenuBarGlance(recent: [], needsYou: true, unreachable: false).showsDot)
    #expect(MenuBarGlance(recent: [], needsYou: false, unreachable: true).showsDot)

    // AppModel APNs registration, test push, and icon selection callback.
    let service = RecordingSurfaceService()
    let app = AppModel(service: service)
    var applied: [AppIconChoice] = []
    app.onAppIconChange = { applied.append($0) }
    app.selectAppIcon(.cockatoo)
    #expect(applied == [.cockatoo])
    #expect(app.appIcon == .cockatoo)

    await app.registerApns(token: "deadbeef", env: .sandbox)
    #expect(service.apnsRegistered == ["deadbeef"])
    #expect(app.notificationsEnabled)

    await app.registerActivity(token: "cafe01", activity: "act-1", env: .sandbox)
    #expect(service.activityRegistered.first?.token == "cafe01")
    #expect(service.activityRegistered.first?.activity == "act-1")

    await app.sendTestPush()
    #expect(app.pushStatus == "sent")

    await app.unregisterApns(env: .sandbox)
    #expect(service.apnsUnregistered == ["deadbeef"])
    #expect(!app.notificationsEnabled)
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
    let targetRow = cache.place(of: "analyst")
    try await SendToThreadIntent.deliver(
        service: service, to: targetRow, personaId: "analyst", agent: "claude", text: "Run the weekly rollup"
    )
    #expect(service.sent.count == 1)
    #expect(service.sent.first?.thread == "t-analyst")
}

// MARK: - macOS Still-Render Surface Verification

#if os(macOS)
    @MainActor
    private func renderSurface<V: View>(
        _ view: V, width: CGFloat, height: CGFloat, scheme: ColorScheme = .dark
    ) -> CGImage? {
        let look = Look(palette: .cooee(scheme), mode: .modern, still: true)
        let framed = view
            .environment(\.look, look)
            .environment(\.colorScheme, scheme)
            .frame(width: width, height: height)
        let renderer = ImageRenderer(content: framed)
        renderer.scale = 1
        renderer.proposedSize = ProposedViewSize(width: width, height: height)
        return renderer.cgImage
    }

    @MainActor @Test func wave9NativeSurfaceViewsRenderCleanly() async throws {
        let cache = Fixtures.sampleGlanceCache(now: 1_760_000_000_000)
        let glance = SurfaceGlance(cache, now: 1_760_000_000_000)
        let runningRow = try #require(cache.glance.running.first)
        let askRow = try #require(cache.glance.asks.first)
        let runningActivity = SurfaceActivity(runningRow, asks: false, personas: cache.personas, now: cache.glance.time)
        let askActivity = SurfaceActivity(askRow, asks: true, personas: cache.personas, now: cache.glance.time)

        let service = RecordingSurfaceService()
        let app = AppModel(service: service)
        await app.refresh()

        let islandModel = NotchIslandModel(serviceProvider: { service })
        islandModel.updatePersonas([Fixtures.chief, Fixtures.analyst, Fixtures.researcher, Fixtures.planner, Fixtures.manager])
        islandModel.apply(cache.glance)

        let quickModel = app.makeQuickComposer()
        quickModel.text = "Deploy staging after tests"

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
            #expect(renderSurface(MenuBarIcon(dot: false), width: 24, height: 24, scheme: scheme) != nil)
            #expect(renderSurface(MenuBarIcon(dot: true), width: 24, height: 24, scheme: scheme) != nil)
            #expect(renderSurface(MenuBarPanel(MenuBarGlance(app: app)), width: 260, height: 280, scheme: scheme) != nil)
            #expect(renderSurface(QuickComposerView(model: quickModel), width: 540, height: 180, scheme: scheme) != nil)
            #expect(renderSurface(NotchIslandView(model: islandModel, notch: 180), width: 420, height: 320, scheme: scheme) != nil)
            #expect(renderSurface(NotchIslandView(model: islandModel, notch: nil), width: 420, height: 320, scheme: scheme) != nil)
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
