// What stays when the owner leaves: a chat's unsent words, a voice note, an answer from a notification, a server.
import CooeeFFI
import Foundation
import Testing

@testable import CooeeUI

@MainActor @Test func openingTheOpenChatAgainLeavesItAsItIs() async throws {
    let app = AppModel(service: FakeService())
    await app.refresh()
    let row = try #require(app.sessions.rows.first)
    app.open(row)
    let chat = try #require(app.chat)
    await chat.open()
    app.open(row)
    app.openThread(id: row.id)
    await app.handleRoute(.thread(row.id))
    app.openNext(row)
    app.openPendingChat()
    #expect(app.chat === chat && !chat.items.isEmpty)
    app.openThread(id: "t-elsewhere")
    #expect(app.chat?.id == "t-elsewhere")
}

@MainActor @Test func messagesThatDidNotGoWaitInTheirChatUntilSentOrDeleted() async throws {
    let service = FakeService()
    let app = AppModel(service: service)
    await app.refresh()
    let (a, b) = (try #require(app.sessions.rows.first), try #require(app.sessions.rows.last))
    app.open(a)
    service.fails = true
    for text in ["one", "two", "three"] {
        app.chat?.draft = text
        await app.chat?.submit()
    }
    app.chat?.draft = "half"
    app.open(b)
    #expect(app.chat?.kept.isEmpty == true && app.chat?.draft.isEmpty == true)
    app.open(a)
    let chat = try #require(app.chat)
    #expect(chat.kept.map(\.text) == ["one", "two", "three"] && chat.draft == "half")
    service.fails = false
    chat.forget(chat.kept[1])
    await chat.resend(chat.kept[0])
    #expect(chat.kept.map(\.text) == ["three"])
    app.unpair()
    #expect(app.unsent(in: a.id).kept.isEmpty)
}

@MainActor @Test(arguments: [false, true])
func aVoiceNoteFinishesAfterItsChatCloses(fails: Bool) async {
    let recorder = FakeVoiceNoteService()
    let service = FakeService()
    let chat = ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service,
        voiceNote: VoiceNoteModel(service: recorder))
    recorder.whileTranscribing = { await chat.close() }
    if fails { recorder.transcribeError = TranscribeError.failed("Down") }
    await chat.voiceNote.beginHold()
    await chat.voiceNote.releaseHold { await chat.sendVoiceNote(transcript: $0, audio: $1) }
    #expect(chat.voiceNote.phase == .idle && recorder.cancelled == 0)
    #expect(service.sentRecords.map(\.text) == (fails ? [] : ["Quick status update"]))
    #expect(chat.attached.map(\.data) == (fails ? [recorder.audioBytes] : []))
}

@MainActor @Test func aRecordingWithoutATranscriptIsAttachedWhenItsChatCloses() async {
    let recorder = FakeVoiceNoteService()
    let chat = ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: FakeService(),
        voiceNote: VoiceNoteModel(service: recorder))
    recorder.transcribeError = TranscribeError.failed("Down")
    await chat.voiceNote.beginHold()
    await chat.voiceNote.releaseHold { await chat.sendVoiceNote(transcript: $0, audio: $1) }
    #expect(chat.attached.isEmpty)
    chat.close()
    #expect(chat.attached.map(\.data) == [recorder.audioBytes] && chat.voiceNote.phase == .idle)
}

@MainActor @Test func anAnswerFromANotificationThatFailsIsKeptAndSaid() async throws {
    let service = RecordingSurfaceService()
    service.failSend = true
    let app = AppModel(service: service)
    var said: [String] = []
    app.onMissedAnswer = { content in
        said.append(content.body)
        #expect(content.title == "Not sent")
        #expect(PushPayload(content: content)?.thread == "t-analyst")
    }
    let answer = { try #require(PushAnswer(action: $0, thread: "t-analyst", item: 7, text: $1)) }
    await app.handlePushAnswer(try answer("reply", "On my way"))
    await app.handlePushAnswer(try answer("say", "Use a branch"))
    await app.handlePushAnswer(try answer("allow", nil))
    #expect(said.count == 3 && said[0].contains("On my way") && said[1].contains("Use a branch"))
    app.openThread(id: "t-analyst")
    #expect(app.chat?.kept.map(\.text) == ["On my way"] && app.chat?.draft == "Use a branch")

    said = []
    let unpaired = AppModel(service: nil)
    unpaired.onMissedAnswer = { said.append($0.body) }
    await unpaired.handlePushAnswer(try answer("deny", nil))
    #expect(said.count == 1)
}

@MainActor @Test func aServerThatWasLeftIsForgottenByWidgetsAndSendsNoMoreNotifications() async throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cooee-left-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: dir) }
    let old = RecordingSurfaceService()
    let app = AppModel(service: old)
    app.glanceFolder = dir
    await app.refresh()
    await app.push.register(token: "phone")
    await app.push.registerActivity(token: "start", activity: nil)
    var moved = 0
    app.push.onMoved = {
        moved += 1
        return ["running"]
    }

    app.unpair()
    #expect(GlanceCache.read(GlanceCache.file(in: dir)) == GlanceCache())
    let new = RecordingSurfaceService()
    app.push.move(to: new)
    await app.push.settled()
    #expect(moved == 2 && old.apnsUnregistered == ["phone"])
    #expect(new.apnsRegistered == ["phone"] && new.activityRegistered.map(\.token) == ["start"])
    #expect(old.activityRemoved == 1)
}

@MainActor @Test func pairingToASecondServerWithoutLeavingTheFirstMovesEveryNotification() async {
    let old = RecordingSurfaceService()
    let push = PushModel(service: old)
    push.onMoved = { ["running"] }
    await push.register(token: "phone")
    await push.registerActivity(token: "start", activity: nil)
    old.unreachable = true
    let new = RecordingSurfaceService()
    new.endpoints = []
    new.unreachable = true

    push.move(to: new)
    let opened = Task { await push.refresh() }
    await push.settled()
    await opened.value
    #expect(new.apnsRegistered.isEmpty && push.enabled, "the page opening meanwhile turns nothing off")
    #expect(old.apnsUnregistered.isEmpty && new.activityRegistered.isEmpty)
    await push.registerActivity(token: "late", activity: "running")

    old.unreachable = false
    new.unreachable = false
    push.catchUp()
    await push.settled()
    #expect(old.apnsUnregistered == ["phone"] && old.activityRemoved == 1)
    #expect(new.apnsRegistered == ["phone"])
    #expect(new.activityRegistered.map(\.token) == ["start"], "the old server's Live Activity stays out")
    push.catchUp()
    await push.settled()
    #expect(old.activityRemoved == 1)
}

@MainActor @Test func aServerLeftIsToldWhileAnotherOneHangs() async {
    let gate = AsyncStream<Void>.makeStream()
    let hung = RecordingSurfaceService()
    hung.hold = { for await _ in gate.stream { return } }
    let second = RecordingSurfaceService()
    let push = PushModel(service: hung)
    push.move(to: second)
    push.move(to: nil)
    await waitUntil { second.activityRemoved == 1 }
    #expect(second.activityRemoved == 1 && second.apnsUnregistered.isEmpty)

    await push.register(token: "late")
    await waitUntil { second.apnsUnregistered == ["late"] }
    #expect(second.apnsUnregistered == ["late"], "the token that came after the move is the one to forget")
    #expect(hung.apnsUnregistered.isEmpty)
    gate.continuation.finish()
    push.catchUp()
    await push.settled()
    push.catchUp()
    await push.settled()
    #expect(hung.apnsUnregistered == ["late"] && hung.activityRemoved == 1)
}

@MainActor @Test func turningNotificationsOffHoldsWhenTheServerCannotBeTold() async {
    let service = RecordingSurfaceService()
    let push = PushModel(service: service)
    var saved: [Bool] = []
    push.onEnabledChange = { saved.append($0) }
    await push.register(token: "phone")
    service.unreachable = true
    await push.unregister()
    await push.refresh()
    #expect(!push.enabled && saved == [true, false] && service.apnsUnregistered.isEmpty)
    service.unreachable = false
    push.catchUp()
    await push.settled()
    #expect(service.apnsUnregistered == ["phone"] && !push.enabled)
}

@MainActor @Test func notificationsTurnedOffWhileTheServerWasDownStayOffAfterARestart() async {
    let service = RecordingSurfaceService()
    let push = PushModel(service: service)
    push.restore(off: true)
    await push.refresh()
    #expect(!push.enabled, "the server still lists this device")
    await push.arrived(token: "phone")
    #expect(service.apnsUnregistered == ["phone"] && service.apnsRegistered.isEmpty && !push.enabled)

    push.onRequest = { await push.arrived(token: "phone") }
    await push.turnOn()
    #expect(service.apnsRegistered == ["phone"] && push.enabled)
}

@MainActor @Test func turningOffBeforeTheTokenArrivesStillTellsTheServer() async {
    let service = RecordingSurfaceService()
    let push = PushModel(service: service)
    await push.unregister()
    await push.arrived(token: "phone")
    #expect(service.apnsUnregistered == ["phone"] && service.apnsRegistered.isEmpty)
}

@MainActor @Test func onlyTheNewestLiveActivityTokenIsSentAgain() async {
    let service = RecordingSurfaceService()
    let push = PushModel(service: service)
    service.unreachable = true
    await push.registerActivity(token: "first", activity: "running")
    await push.registerActivity(token: "second", activity: "running")
    service.unreachable = false
    push.catchUp()
    await push.settled()
    push.catchUp()
    await push.settled()
    #expect(service.activityRegistered.map(\.token) == ["second"])
}

@MainActor @Test func aCallThatFailsSendsTheWordsAlreadyBeingWrittenDown() async {
    let audio = FakeCallAudio()
    let gate = AsyncStream<Void>.makeStream()
    audio.onTake = { _ in
        for await _ in gate.stream { break }
        return "book it"
    }
    let call = CallModel(audio: audio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)
    await chat.startCall()
    audio.emit(.vad(.speech))
    audio.emit(.vad(.silence))
    await waitUntil { audio.takeCalls.count == 1 }
    audio.emit(.error("The microphone stopped."))
    for _ in 0..<20 { await Task.yield() }
    #expect(call.snapshot.failure == nil && service.spoken.isEmpty)
    gate.continuation.finish()
    await waitUntil { call.snapshot.failure != nil }
    #expect(service.spoken == ["book it"] && call.snapshot.failure == "The microphone stopped.")
    await call.end()
}

@Test func wordsSaidBeforeTheAudioDeviceChangedAreStillSent() async throws {
    let engine = LiveCallAudioEngine(
        session: AudioSessionController(), detector: ConstantDetector(prob: 0.95),
        synthesizer: FakeSystemSynth(), whisperRuntime: nil, appleFallback: FakeAppleTranscriber(reply: "book it"))
    let signals = await engine.beginTestSession(turns: defaultTurns(pauseMs: nil))
    await engine.endWordsSaidSoFar()
    await engine.ingestForTesting([Float](repeating: 0.5, count: 512 * 10))
    await engine.endWordsSaidSoFar()
    let said = try await engine.take(useWhisper: false, modelFolder: nil, locale: Locale(identifier: "en_US"))
    await engine.stop()
    #expect(said == "book it")
    var edges: [CallSignal] = []
    for await signal in signals {
        if case .vad = signal { edges.append(signal) }
    }
    #expect(edges == [.vad(.speech), .vad(.silence)])
}

@Test func aCallIsBuiltAgainOnlyWhenItsEngineStoppedUnderIt() async {
    let engine = LiveCallAudioEngine()
    #expect(await !engine.needsRebuild)
    _ = await engine.beginTestSession(turns: defaultTurns(pauseMs: nil))
    #expect(await engine.needsRebuild)
    await engine.stop()
    #expect(await !engine.needsRebuild)
}
