// The chat's rows, the clock, the commands, and the chat model folding its stream and the owner's moves.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

@Test func aRunOfToolCallsFoldsIntoOneGroupAndTheStreamingReplyComesLast() {
    let rows = Timeline.rows(Fixtures.analystItems, streaming: "so far")
    guard case .tools(_, let first) = rows[1], case .tools(_, let second) = rows[3] else {
        Issue.record("no groups: \(rows)")
        return
    }
    #expect(first.count == 3)
    #expect(second.map(\.status) == [.done, .failed, .running])
    #expect(rows.last == .streaming(text: "so far"))
    #expect(Timeline.rows([], streaming: "").isEmpty)
}

@Test func theClockSaysRowTimesAndElapsedTurns() {
    let now = Date(timeIntervalSince1970: 10_000)
    #expect(Clock.since(9_990_000, now: now) == "now")
    #expect(Clock.since(10_000_000 - 12 * 60_000, now: now) == "12m")
    #expect(Clock.since(nil) == "")
    #expect(Clock.elapsed(72) == "1m 12s")
    #expect(Clock.elapsed(9) == "9s")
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
    var read: [(thread: String, item: UInt64)] = []
    var eventsCalls = 0
    var fails = false
    var startFails = false
    var pausePage: (@Sendable () async throws -> Void)?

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

    func unqueue(thread: String, randomId: String) async throws -> [QueuedMessage] { [] }
    func sendNow(thread: String, randomId: String) async throws -> [QueuedMessage] { [] }
    func stop(thread: String) async throws {}
    func passkeyChallenge() async throws -> Challenge { Challenge(challenge: "", ids: []) }
    func registerPasskey(passkey: NewPasskey) async throws {}
    func answer(thread: String, item: UInt64, option: String, value: String?, passkey: Assertion?) async throws {
        answered.append("\(item):\(option):\(value ?? ""):\(passkey != nil)")
    }
    func markRead(thread: String, item: UInt64) async throws {
        read.append((thread, item))
    }
    func events(threadId: String, since: String, listener: EventListener) throws -> Subscription {
        eventsCalls += 1
        throw Down()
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
    #expect(chat.rows.last == .streaming(text: "Checking page 9 against the 10-Q now and Q2"))
    // Updating an earlier agent reply must not clear the live streaming text.
    chat.apply(.item(item: Fixtures.item(5, .agent(text: "Edited earlier reply"))))
    #expect(chat.rows.last == .streaming(text: "Checking page 9 against the 10-Q now and Q2"))
    await chat.hear(.event(.item(item: Fixtures.item(9, .agent(text: "Done.")))))
    #expect(chat.rows.last == .agent(id: 9, text: "Done."))
    #expect(service.read.last?.item == 9)
    chat.apply(.state(turn: .idle))
    #expect(chat.workingSince == nil)
    chat.apply(.item(item: Fixtures.item(9, .agent(text: "Done!"))))
    #expect(chat.items.filter { $0.id == 9 }.count == 1)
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
    #expect(chat.rows.last == .you(id: 50, text: "thanks", files: []))
}

@MainActor @Test func aFailedSendKeepsItsAttachmentsAndKeyOnResend() async {
    let service = FakeService()
    service.fails = true
    let file = CooeeFFI.Attachment(name: "deck.pdf", data: Data([1, 2, 3]))
    let chat = ChatModel(id: "t-x", title: "X", persona: nil, service: service)
    chat.attached = [file]
    await chat.submit()
    #expect(chat.kept?.text == "" && chat.kept?.files == [file] && chat.problem != nil)
    let firstKey = chat.kept?.randomId
    service.fails = false
    await chat.resend()
    #expect(chat.kept == nil && chat.problem == nil && service.sentRecords.count == 2)
    #expect(service.sentRecords[1].randomId == firstKey)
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
    let ask = Fixtures.ask(.approval, 2, "Allow?", "fetch", [Fixtures.option("allow", "Allow once", "allow_once")])
    await chat.answer(ask, ask.options[0])
    #expect(service.answered == ["2:allow::false"])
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
    #expect(demo.sessions.rows.count == 5)

    let live = AppModel.launch(
        arguments: ["-look", "terminal"], environment: ["COOEE_SERVER": "http://127.0.0.1:4747"],
        savedURL: nil, savedToken: nil, device: "Mac")
    #expect(live.isPaired && live.problem == nil && live.mode == .terminal)
}
