// The chat's rows, the clock, the commands, and the chat model folding its stream and the owner's moves.
import CooeeFFI
import Foundation
import Testing
#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

@testable import CooeeUI

/// The reply row that says `text` in one bubble.
private func said(_ id: String, _ text: String) -> ChatRow {
    .reply(id: id, [ReplyPart(id: "\(id)-0", blocks: [.paragraph(text)], mark: id == "a9" ? Mark(item: 9, given: []) : nil)])
}

@Test func stepsFoldIntoOneLineAndTheOneStillRunningStaysOut() {
    let rows = Timeline.rows(Fixtures.analystItems, streaming: "so far")
    let steps = rows.compactMap { if case .tools(_, let lines) = $0 { lines.map(\.status) } else { nil } }
    #expect(steps == [[.done, .done, .done], [.done, .failed]])
    #expect(rows.last == said("streaming", "so far▍"))
    #expect(Timeline.rows([], streaming: "").isEmpty)
}

@Test func repliesThatFollowEachOtherShareOneRunAndATableHasItsOwnBubble() {
    let table = "Two work.\n\nPick one.\n\n| Ferry |\n|---|\n| Fast |"
    let items = [
        Fixtures.item(1, .you(text: "Hi", files: [], voice: false)), Fixtures.item(2, .agent(text: table)),
        Fixtures.item(3, .agent(text: "Want seats?")),
    ]
    guard case .day = Timeline.rows(items).first, case .reply(_, let parts) = Timeline.rows(items).last else {
        Issue.record("no day line or reply")
        return
    }
    #expect(parts.map(\.blocks.count) == [2, 1, 1])
    #expect(parts.map { $0.mark?.item } == [nil, 2, 3], "a message's last bubble takes its reactions")
}

@Test func aBotsFileSitsUnderItsReplyAndTheOwnersLosesItsStoredPrefix() {
    var plan = ownFile(name: "1798178881000-0-plan.pdf")
    #expect((plan.title, plan.badge, plan.kind) == ("plan.pdf", "PDF", .pdf))
    plan.about = "2 pages · 84 KB"
    let items = [Fixtures.item(1, .agent(text: "Here it is.")), Fixtures.item(2, .file(file: plan))]
    guard case .reply(_, let parts) = Timeline.rows(items).last else {
        Issue.record("no reply")
        return
    }
    #expect(parts.map(\.file) == [nil, plan])
}

@Test func theClockSaysRowTimes() {
    let now = Date(timeIntervalSince1970: 10_000)
    #expect(Clock.since(9_990_000, now: now) == "now")
    #expect(Clock.since(10_000_000 - 12 * 60_000, now: now) == "12m")
    #expect(Clock.since(nil) == "")
}

@Test func slashFiltersAsYouTypeAndStopsAtASpace() {
    let all = Commands.cooee(model: "GPT-5.5")
    #expect(Commands.matching("/m", in: all).map(\.name) == ["/model"])
    #expect(Commands.matching("/", in: all).count == 3)
    #expect(Commands.matching("/model gpt", in: all).isEmpty)
    #expect(Commands.matching("hi", in: all).isEmpty)
    #expect(all[2].detail == "Switch the model · GPT-5.5")
}

/// A service that records the moves and can fail or pause them deterministically.
final class FakeService: ChatService, @unchecked Sendable {
    struct Down: Error {}
    struct SentRecord: Equatable {
        let text: String
        let randomId: String
        let files: [CooeeFFI.Attachment]
    }
    var sent: [String] = []
    var sentRecords: [SentRecord] = []
    var queued: [String] = []
    var started: [String] = []
    var answered: [String] = []
    var acts: [CardAnswer] = []
    var retries = 0
    var reacted: [String] = []
    var moved: [String] = []
    var read: [(thread: String, item: UInt64)] = []
    var eventsCalls = 0
    var subscribe: ((String) -> Subscription)?
    var fails = false
    var startFails = false
    var pausePage: (@Sendable () async throws -> Void)?
    var pausePairCode: (@Sendable () async throws -> Void)?
    var pairCodes = ["730518", "164209"]
    var pairCodeCalls = 0
    /// The last code made, the only one that works.
    var openCode: String?

    func sessions() async throws -> Sessions { Fixtures.sessions }
    func page(thread: String, around: UInt64?, before: UInt32) async throws -> ThreadPage {
        if let pausePage { try await pausePage() }
        return try await FixtureService().page(thread: thread, around: around, before: before)
    }
    func start(persona: String, agent: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws
        -> String
    {
        if startFails { throw Down() }
        started.append(text)
        return "t-new"
    }
    var spoken: [String] = []
    var spokenCalls: [(text: String, queue: Bool)] = []
    var filesByName: [String: Data] = [:]
    var pauseCatalog: (@Sendable () async throws -> Void)?
    var pauseSend: (@Sendable () async throws -> Void)?

    func send(thread: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws -> ChatItem {
        if let pauseSend { try await pauseSend() }
        sentRecords.append(SentRecord(text: text, randomId: randomId, files: files))
        if fails { throw Down() }
        sent.append(text)
        return Fixtures.item(50, .you(text: text, files: files.map(\.name), voice: false))
    }
    var pauseSay: (@Sendable (String) async throws -> Void)?

    func say(thread: String, text: String, randomId: String, queue: Bool) async throws {
        if let pauseSay { try await pauseSay(text) }
        if fails { throw Down() }
        spoken.append(text)
        spokenCalls.append((text, queue))
    }
    var pauseFile: (@Sendable (String) async throws -> Void)?

    func file(thread: String, name: String) async throws -> Data {
        if let pauseFile { try await pauseFile(name) }
        if fails { throw Down() }
        return filesByName[name] ?? Data()
    }
    var customCatalog: SpeechCatalog?
    var failCatalog = false

    func speechCatalog() async throws -> SpeechCatalog {
        if let pauseCatalog { try await pauseCatalog() }
        if failCatalog { throw Down() }
        if let customCatalog { return customCatalog }
        return try await FixtureService().speechCatalog()
    }
    func queue(thread: String, text: String, randomId: String, files: [CooeeFFI.Attachment]) async throws -> [QueuedMessage] {
        queued.append(text)
        return [
            QueuedMessage(
                text: text, randomId: randomId, files: files.map(\.name), voice: false, routine: nil,
                denied: nil, acted: nil)
        ]
    }
    var serverURL: URL? { nil }

    var stopCount = 0
    var pickedModels: [(thread: String, model: String, effort: String?)] = []
    var pickModelFails = false

    func unqueue(thread: String, randomId: String) async throws -> [QueuedMessage] { [] }
    func sendNow(thread: String, randomId: String) async throws -> [QueuedMessage] { [] }
    func stop(thread: String) async throws { stopCount += 1 }
    func passkeyChallenge() async throws -> Challenge { Challenge(challenge: "", ids: []) }
    func registerPasskey(passkey: NewPasskey) async throws {}
    func answer(thread: String, item: UInt64, option: String, value: String?, passkey: Assertion?) async throws {
        answered.append("\(item):\(option):\(value ?? ""):\(passkey != nil)")
    }
    func act(thread: String, item: UInt64, answer: CardAnswer) async throws { acts.append(answer) }
    func react(thread: String, item: UInt64, emoji: String, on: Bool) async throws { reacted.append("\(item) \(emoji) \(on)") }
    func moveChat(thread: String, bot: String?, what: ChatMove) async throws {
        if fails { throw Down() }
        moved.append("\(thread) \(bot ?? "") \(what)")
    }
    func retry(thread: String) async throws { retries += 1 }
    func markRead(thread: String, item: UInt64) async throws {
        read.append((thread, item))
    }
    func pickModel(thread: String, model: String, effort: String?) async throws -> ChatItem {
        if pickModelFails { throw FfiError.Http(status: 400, text: "unknown model \(model)") }
        pickedModels.append((thread, model, effort))
        let m = model.isEmpty ? "default" : model
        let e = effort.map { $0.isEmpty ? "default" : $0 } ?? "kept"
        return Fixtures.item(60, .note(text: "model \(m) · effort \(e) from the next start"))
    }
    func events(threadId: String, since: String, listener: EventListener) throws -> Subscription {
        eventsCalls += 1
        guard let subscribe else { throw Down() }
        return subscribe(threadId)
    }
    func homeChanges(listener: EventListener) throws -> Subscription { throw Down() }
}

@MainActor @Test func theStreamFoldsItemsTextAndTheTurnIn() async {
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service)
    await chat.open()
    #expect(chat.turn.working && chat.workingSince != nil)
    #expect(service.read.last?.thread == "t-analyst" && service.read.last?.item == 8)
    chat.apply(.text(text: " and Q2"))
    #expect(chat.rows.last == said("streaming", "Checking page 9 against the 10-Q now and Q2▍"))
    // Updating an earlier agent reply must not clear the live streaming text.
    chat.apply(.item(item: Fixtures.item(5, .agent(text: "Edited earlier reply"))))
    #expect(chat.rows.last == said("streaming", "Checking page 9 against the 10-Q now and Q2▍"))
    await chat.hear(.event(.item(item: Fixtures.item(9, .agent(text: "Done.")))))
    #expect(chat.rows.last == said("a9", "Done."))
    #expect(service.read.last?.item == 9)
    chat.apply(.state(turn: .idle))
    #expect(chat.workingSince == nil)
    chat.apply(.item(item: Fixtures.item(9, .agent(text: "Done!"))))
    #expect(chat.items.filter { $0.id == 9 }.count == 1)
}

@MainActor @Test func anAskBeforeThePageIsShownOnceUntilItsItemComes() async throws {
    let newer = Fixtures.item(1, .note(text: "Update Cooee to see this"))
    let known = Fixtures.card(1, Fixtures.choice("Which?", ["A", "B"]))
    for (seats, last) in [([], Fixtures.said(9, Fixtures.planner, "Hi")), ([Fixtures.seated(Fixtures.planner)], Fixtures.item(9, .agent(text: "Hi")))] {
        for ask in [newer, known] {
            let chat = ChatModel(id: "t", title: "Trip", persona: nil, service: nil)
            chat.seats = seats
            var page = try await FixtureService().page(thread: "t-new", around: nil, before: 50)
            (page.items, page.waiting) = ([last], ask)
            chat.show(page)
            let row = try #require(Timeline.rows([ask]).last)
            #expect(chat.rows.last == row && chat.waiting == ask)
            chat.apply(.item(item: Fixtures.item(10, .agent(text: "More"))))
            #expect(chat.rows.last == row, "another item leaves it there")
            chat.apply(.item(item: ask))
            #expect(chat.waiting == nil && chat.rows.filter { $0 == row }.count == 1)
        }
    }
}

@MainActor @Test func aMessageQueuesWhileTheAgentWorksAndSendsOtherwise() async {
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service)
    await chat.open()
    chat.draft = "Also Q2"
    await chat.submit()
    #expect(service.queued == ["Also Q2"] && chat.draft.isEmpty)
    chat.apply(.state(turn: .idle))
    chat.draft = "  thanks \n"
    await chat.submit()
    #expect(service.sent == ["thanks"])
    #expect(chat.rows.last == .you(Mark(item: 50, given: []), text: "thanks", files: []))
}

@MainActor @Test func aFailedSendKeepsItsAttachmentsAndKeyOnResend() async throws {
    let service = FakeService()
    service.fails = true
    let file = CooeeFFI.Attachment(name: "deck.pdf", data: Data([1, 2, 3]))
    let chat = ChatModel(id: "t-x", title: "X", persona: nil, service: service)
    chat.attached = [file]
    await chat.submit()
    #expect(chat.kept.first?.text == "" && chat.kept.first?.files == [file] && chat.problem != nil)
    let kept = try #require(chat.kept.first)
    service.fails = false
    await chat.resend(kept)
    #expect(chat.kept.isEmpty && chat.problem == nil && service.sentRecords.count == 2)
    #expect(service.sentRecords[1].randomId == kept.randomId)
    #expect(service.sentRecords[1].files == [file])
}

@MainActor private final class Latch {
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

@MainActor @Test func closingBeforePageLoadsNeverOpensTheStream() async {
    let service = FakeService()
    let arrived = Latch()
    let release = Latch()
    service.pausePage = {
        await MainActor.run { arrived.signal() }
        await release.wait()
    }
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service)
    let opening = Task { await chat.open() }
    await arrived.wait()
    chat.close()
    release.signal()
    await opening.value
    #expect(service.eventsCalls == 0 && service.read.isEmpty)
}

@MainActor @Test func editingAQueuedMessagePreservesDraftAndFiles() async {
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "K", persona: nil, service: service)
    await chat.open()
    let file = CooeeFFI.Attachment(name: "notes.txt", data: Data([4, 5]))
    chat.draft = "Check notes"
    chat.attached = [file]
    await chat.submit()
    chat.draft = "Already typing"
    chat.problem = "earlier transient error"
    await chat.edit(chat.queue[0])
    #expect(chat.draft == "Check notes\nAlready typing")
    #expect(chat.attached == [file] && chat.queue.isEmpty && chat.problem == nil)
    // A queued message whose file bytes aren't on this device cannot be edited without losing them.
    let remote = QueuedMessage(
        text: "Remote", randomId: "r-remote", files: ["remote.pdf"], voice: false,
        routine: nil, denied: nil, acted: nil)
    #expect(!chat.canEdit(remote))
    await chat.edit(remote)
    #expect(chat.problem != nil && chat.draft == "Check notes\nAlready typing")
}

@MainActor @Test func aCardIsAnsweredWithItsOption() async {
    let service = FakeService()
    let chat = ChatModel(id: "t-researcher", title: "R", persona: nil, service: service)
    await chat.answer(2, Fixtures.option("allow", "Allow once", "allow_once"), title: "Allow?")
    #expect(service.answered == ["2:allow::false"])
}

@MainActor @Test func aFailedReplyOffersRetryAndTheOtherAccountUntilItWorksAgain() async throws {
    let service = FakeService()
    let chat = ChatModel(id: "t-researcher", title: "R", persona: nil, service: service)
    await chat.open()
    let failure = try #require(chat.failure)
    #expect(failure.accounts.map(\.label) == ["ChatGPT · work"])
    #expect(chat.rows.last == .failed(failure))
    #expect(!chat.rows.contains { $0.id == "n5" }, "the account card is part of the failure")
    await chat.retry()
    await chat.act(3, .choice(value: "9:20 fast"))
    #expect(service.retries == 1 && service.acts == [.choice(value: "9:20 fast")])
    chat.apply(.state(turn: Fixtures.analystTurn))
    #expect(chat.failure == nil)
}

@MainActor @Test func aReactionAndAMenuMoveReachTheServerAndHidingLeavesTheChat() async throws {
    let service = FakeService()
    let app = AppModel(service: service)
    await app.refresh()
    let row = try #require(app.sessions.rows.first)
    app.open(row)
    await app.chat?.react(5, "🎉", on: true)
    #expect(service.reacted == ["5 🎉 true"])
    await app.move(row, .mute(on: true))
    #expect(app.chat != nil)
    await app.move(row, .hide)
    #expect(app.chat == nil && service.moved.count == 2)
    #expect(service.moved.last?.hasPrefix("t-analyst analyst") == true)
    service.fails = true
    await app.move(row, .unread)
    #expect(app.problem != nil)
}

@MainActor @Test func sessionsOpenARowsChatAndNewChatRejectsEmptyAndKeepsSheetOnFailure() async {
    let service = FakeService()
    let app = AppModel(service: service)
    await app.refresh()
    #expect(app.sessions.rows.count == 5)
    app.open(app.sessions.rows[0])
    #expect(app.chat?.persona?.name == "Analyst")
    app.open(PinnedBird(persona: Fixtures.chief, mood: .idle, unread: 0))
    #expect(app.chat?.id == "t-chief")
    app.newChat = Fixtures.planner
    #expect(await app.start(with: Fixtures.planner, saying: "   \n ") == false)
    #expect(service.started.isEmpty && app.newChat == Fixtures.planner)
    service.startFails = true
    #expect(await app.start(with: Fixtures.planner, saying: "Plan my week") == false)
    #expect(app.newChat == Fixtures.planner && app.problem != nil)
    service.startFails = false
    #expect(await app.start(with: Fixtures.planner, saying: "Plan my week") == true)
    #expect(app.newChat == nil && app.problem == nil && app.chat?.id == "t-new")
}

@MainActor @Test func launchShowsUnpairedOrErrorUnlessFixturesOrValidServerIsConfigured() async {
    let unpaired = AppModel.launch(arguments: [], environment: [:], savedURL: nil, savedToken: nil, device: "Mac")
    #expect(!unpaired.isPaired && unpaired.problem == nil)
    await unpaired.refresh()
    #expect(unpaired.sessions.rows.isEmpty)

    let bad = AppModel.launch(
        arguments: [], environment: ["COOEE_SERVER": "ftp://bad"], savedURL: nil, savedToken: nil, device: "Mac")
    #expect(!bad.isPaired && bad.problem != nil)

    let demo = AppModel.launch(arguments: ["-fixtures"], environment: [:], savedURL: nil, savedToken: nil, device: "Mac")
    #expect(demo.isPaired && demo.problem == nil)
    await demo.refresh()
    #expect(demo.sessions.rows.count == 6)

    let live = AppModel.launch(
        arguments: [], environment: ["COOEE_SERVER": "http://127.0.0.1:4747"],
        savedURL: nil, savedToken: nil, device: "Mac")
    #expect(live.isPaired && live.problem == nil)
}

@Test func slashCommandParserRecognisesModelAndStopWithoutHijackingOrdinaryText() {
    #expect(Commands.parse("/model gpt-5.5") == .model("gpt-5.5"))
    #expect(Commands.parse("  /MODEL   claude-sonnet  ") == .model("claude-sonnet"))
    #expect(Commands.parse("/model default") == .model(""))
    #expect(Commands.parse("/model DEFAULT") == .model(""))
    #expect(Commands.parse("/model") == .model(nil))
    #expect(Commands.parse("/model   ") == .model(nil))
    #expect(Commands.parse("/stop") == .stop)
    #expect(Commands.parse("/STOP") == .stop)
    #expect(Commands.parse("/modelsomething") == nil)
    #expect(Commands.parse("/model gpt-5.5\nsecond line") == nil)
    // Pasted multi-line text never runs a command, whatever its line breaks.
    #expect(Commands.parse("/model gpt-5.5\r\nsecond line") == nil)
    #expect(Commands.parse("/model gpt-5.5\rsecond line") == nil)
    #expect(Commands.parse("/model gpt-5.5\u{2028}second line") == nil)
    #expect(Commands.parse("/model gpt-5.5\u{2029}second line") == nil)
    #expect(Commands.parse("/model gpt-5.5\u{85}second line") == nil)
    #expect(Commands.parse("/stop\r\n") == .stop)
    #expect(Commands.matching("/mo\r\nx", in: Commands.cooee(model: "")).isEmpty)
    #expect(Commands.parse("hello /model gpt-5.5") == nil)
}

@MainActor @Test func submittingSlashModelSwitchesThreadModelInsteadOfSendingText() async {
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service)
    await chat.open()
    #expect(chat.turn.working)

    // Works even while a turn is running — never queued or sent as literal chat text.
    chat.draft = "/model claude-sonnet-4"
    await chat.submit()
    #expect(service.sent.isEmpty && service.queued.isEmpty)
    #expect(service.pickedModels.count == 1)
    #expect(service.pickedModels[0].thread == "t-analyst")
    #expect(service.pickedModels[0].model == "claude-sonnet-4")
    // The thread's saved effort is kept: `/model` sends no effort rather than resetting it.
    #expect(service.pickedModels[0].effort == nil)
    #expect(chat.draft.isEmpty && chat.problem == nil && chat.kept.isEmpty)
    #expect(chat.persona?.model == "claude-sonnet-4")
    #expect(chat.commands[2].detail == "Switch the model · claude-sonnet-4")
    #expect(chat.items.contains { $0.id == 60 })

    // An explicit effort is passed through unchanged.
    #expect(await chat.pickModel("gpt-5.5", effort: "high"))
    #expect(service.pickedModels.last?.effort == "high")
    #expect(chat.items.last?.body == .note(text: "model gpt-5.5 · effort high from the next start"))

    // `/model default` resets to empty string.
    chat.draft = "/model default"
    await chat.submit()
    #expect(service.pickedModels.last?.model == "")
    #expect(chat.persona?.model == "")

    // Bare `/model` surfaces a usage hint and does not send literal text.
    chat.draft = "/model"
    await chat.submit()
    #expect(service.sent.isEmpty && service.queued.isEmpty && service.pickedModels.count == 3)
    #expect(chat.problem != nil)

    // A rejected model restores the draft so the owner can fix it without creating an unsent bubble.
    service.pickModelFails = true
    chat.draft = "/model bogus"
    await chat.submit()
    #expect(chat.draft == "/model bogus" && chat.kept.isEmpty && chat.problem != nil)

    // `/stop` invokes stop() without sending literal text.
    service.pickModelFails = false
    chat.draft = "/stop"
    await chat.submit()
    #expect(service.stopCount == 1 && service.sent.isEmpty && chat.draft.isEmpty)
}

@MainActor @Test func birdDriverDisplayLinkProxyBreaksRetainCycleAndStopsOffWindow() {
    let frame = StageFrame(
        species: .galah, colorway: 0, mood: .idle, elapsedSecs: 0, audioLevel: 0, dark: true)
    weak var weakDriver: BirdDriver?
    var proxyRef: DisplayLinkProxy?
    #if os(macOS)
        do {
            let window = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: 120, height: 120),
                styleMask: [.borderless], backing: .buffered, defer: false)
            let view = BirdLayerView(frame: NSRect(x: 0, y: 0, width: 88, height: 88))
            let driver = BirdDriver(frame: frame)
            weakDriver = driver
            view.driver = driver
            window.contentView?.addSubview(view)
            #expect(driver.isRunning)
            view.removeFromSuperview()
            #expect(!driver.isRunning)

            // Reattach to window, drop strong references without calling stop() -> no retain cycle.
            window.contentView?.addSubview(view)
            #expect(driver.isRunning)
            proxyRef = driver.makeProxy()
            view.driver = nil
        }
    #elseif os(iOS)
        do {
            let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 120, height: 120))
            let view = BirdLayerView(frame: CGRect(x: 0, y: 0, width: 88, height: 88))
            let driver = BirdDriver(frame: frame)
            weakDriver = driver
            view.driver = driver
            window.addSubview(view)
            #expect(driver.isRunning)
            view.removeFromSuperview()
            #expect(!driver.isRunning)

            window.addSubview(view)
            #expect(driver.isRunning)
            proxyRef = driver.makeProxy()
            view.driver = nil
        }
    #endif
    #expect(weakDriver == nil)
    #expect(proxyRef?.target == nil)
}
