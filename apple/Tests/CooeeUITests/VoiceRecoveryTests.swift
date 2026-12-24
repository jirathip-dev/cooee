// Voice edges: a call joined mid-reply, a voice note whose transcription failed, and the playback cache's bounds.
import CooeeFFI
import Foundation
import Testing
@testable import CooeeUI

private func turn(_ text: String, _ state: String) -> TurnState {
    TurnState(text: text, state: state, note: nil, context: nil, capabilities: nil, effort: nil, policy: nil)
}

@MainActor private func callChat(_ audio: FakeCallAudio, _ service: FakeService = FakeService()) -> ChatModel {
    ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service,
        call: CallModel(audio: audio, pauseWait: { _ in await Task.yield() }))
}

@MainActor private func noteChat(_ recorder: FakeVoiceNoteService, _ service: FakeService) -> ChatModel {
    ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service,
        voiceNote: VoiceNoteModel(service: recorder))
}

@MainActor private func recordLocked(_ note: VoiceNoteModel) async {
    await note.beginHold()
    await note.updateDrag(CGSize(width: 0, height: -90))
}

@MainActor @Test(arguments: ["working", "blocked"])
func callJoinedMidReplySpeaksTheWholeSentence(state: String) async {
    let audio = FakeCallAudio()
    let chat = callChat(audio)
    chat.apply(.state(turn: turn("", "working")))
    chat.apply(.text(text: "Do not "))
    chat.apply(.state(turn: turn("Do not ", state)))

    await chat.startCall()
    #expect(audio.spokenLines.isEmpty)
    chat.apply(.text(text: "delete."))
    chat.apply(.item(item: Fixtures.item(201, .agent(text: "Do not delete."))))
    await waitUntil { !audio.spokenLines.isEmpty }
    #expect(audio.spokenLines.map(\.text) == ["Do not delete."])
    await chat.call.end()
}

@MainActor @Test(arguments: [["working", "blocked", "working"], ["blocked", "blocked"], ["blocked", "blocked", "working"]])
func approvalAfterJoiningKeepsTheReplySoFar(states: [String]) async {
    let audio = FakeCallAudio()
    let chat = callChat(audio)
    chat.apply(.state(turn: turn("Do not ", states[0])))
    await chat.startCall()
    for state in states.dropFirst() { chat.apply(.state(turn: turn("Do not ", state))) }

    chat.apply(.text(text: "delete."))
    chat.apply(.item(item: Fixtures.item(201, .agent(text: "Do not delete."))))
    await waitUntil { !audio.spokenLines.isEmpty }
    #expect(audio.spokenLines.map(\.text) == ["Do not delete."])
    await chat.call.end()
}

/// The owner answers (or a noise opens the gate) while an approval is open; `joining` starts the call during the wait.
@MainActor @Test(arguments: ["Yes", ""], [false, true])
func speechDuringAnApprovalWaitStillSpeaksTheOutcome(heard: String, joining: Bool) async {
    let audio = FakeCallAudio()
    audio.nextTranscript = heard
    let chat = callChat(audio)
    let call = chat.call
    chat.apply(.state(turn: turn("", "working")))
    if !joining { await chat.startCall() }
    chat.apply(.text(text: "I need approval. "))
    chat.apply(.state(turn: turn("I need approval. ", "blocked")))
    if joining { await chat.startCall() }
    await waitUntil { !audio.spokenLines.isEmpty && !call.snapshot.playing }
    #expect(!call.snapshot.playing && call.mood == .idle)
    await waitUntil { !audio.replyPlaying }
    #expect(!audio.replyPlaying)

    audio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    audio.emit(.vad(.silence))
    await waitUntil { audio.takeCalls.count == 1 && !call.transcribing && !call.sending }
    #expect(audio.takeCalls.count == 1 && !call.transcribing)

    chat.apply(.state(turn: turn("I need approval. ", "working")))
    chat.apply(.text(text: "Done, deleted three files."))
    chat.apply(.item(item: Fixtures.item(201, .agent(text: "I need approval. Done, deleted three files."))))
    chat.apply(.state(turn: turn("", "done")))
    await waitUntil { audio.spokenLines.count == 2 }
    #expect(audio.spokenLines.map(\.text) == ["I need approval.", "Done, deleted three files."])
    await call.end()
}

@MainActor @Test(arguments: ["done", "error", "ended"])
func turnOverAfterJoiningDropsTheUnfinishedReply(state: String) async {
    let audio = FakeCallAudio()
    let chat = callChat(audio)
    chat.apply(.state(turn: turn("Do not ", "blocked")))
    await chat.startCall()
    chat.apply(.state(turn: turn("", state)))

    chat.apply(.state(turn: turn("", "working")))
    chat.apply(.text(text: "All clear."))
    chat.apply(.item(item: Fixtures.item(201, .agent(text: "All clear."))))
    await waitUntil { !audio.spokenLines.isEmpty }
    #expect(audio.spokenLines.map(\.text) == ["All clear."])
    await chat.call.end()
}

@MainActor @Test func textStreamedWhileACallStartsIsSpokenOnce() async {
    let audio = FakeCallAudio()
    let service = FakeService()
    let chat = callChat(audio, service)
    let gate = AsyncStream.makeStream(of: Void.self)
    let loading = TestFlag()
    service.pauseCatalog = {
        loading.mark()
        for await _ in gate.stream { break }
    }
    chat.apply(.state(turn: turn("", "working")))
    chat.apply(.text(text: "Do "))
    let joining = Task { await chat.startCall() }
    await waitUntil { loading.isSet }
    chat.apply(.text(text: "not "))
    gate.continuation.finish()
    await joining.value

    chat.apply(.text(text: "delete. Keep it. "))
    chat.apply(.item(item: Fixtures.item(201, .agent(text: "Do not delete. Keep it."))))
    await waitUntil { audio.spokenLines.count == 2 }
    #expect(audio.spokenLines.map(\.text) == ["Do not delete.", "Keep it."])
    await chat.call.end()
}

@MainActor @Test func callJoinedAfterAFailedTurnStaysQuiet() async {
    let audio = FakeCallAudio()
    let chat = callChat(audio)
    chat.apply(.state(turn: turn("Half an answer. ", "error")))
    await chat.startCall()
    #expect(chat.call.active && !chat.call.snapshot.playing)
    #expect(audio.spokenLines.isEmpty)
    await chat.call.end()
}

@MainActor @Test func failedTranscriptionKeepsTheRecordingAndRetrySendsIt() async {
    let recorder = FakeVoiceNoteService()
    let service = FakeService()
    let chat = noteChat(recorder, service)
    let note = chat.voiceNote
    let kept = VoiceNotePhase.untranscribed(
        UntranscribedNote(audio: VoiceNoteAudio(data: recorder.audioBytes, seconds: 5), goal: .send))

    recorder.transcribeError = TranscribeError.recognizerUnavailable
    await note.beginHold()
    await note.releaseHold { await chat.sendVoiceNote(transcript: $0, audio: $1) }
    #expect(note.phase == kept)
    #expect(service.sentRecords.isEmpty)
    #expect(chat.activeProblem == TranscribeError.recognizerUnavailable.localizedDescription)
    #expect(!note.isCapturing)

    // A retry that finds no speech keeps the recording too.
    recorder.transcribeError = nil
    recorder.transcript = " \n"
    await chat.retryTranscription()
    #expect(note.phase == kept)
    #expect(service.sentRecords.isEmpty)

    recorder.transcript = "Quick status update"
    await chat.retryTranscription()
    #expect(note.phase == .idle)
    #expect(chat.activeProblem == nil)
    #expect(recorder.transcribed == Array(repeating: recorder.audioBytes, count: 3))
    #expect(service.sentRecords.map(\.text) == ["Quick status update"])
    #expect(service.sentRecords.first?.files.first?.data == recorder.audioBytes)
}

@MainActor @Test func untranscribedDraftRetriesIntoTheDraftOrIsEditedOrDiscarded() async {
    let recorder = FakeVoiceNoteService()
    let service = FakeService()
    let chat = noteChat(recorder, service)
    let note = chat.voiceNote
    let fail = { @MainActor in
        recorder.transcribeError = TranscribeError.failed("Down")
        await recordLocked(note)
        await note.stopToDraft { chat.attachVoiceNote(transcript: $0, audio: $1) }
    }

    await fail()
    #expect(chat.attached.isEmpty)
    recorder.transcribeError = nil
    await chat.retryTranscription()
    #expect(service.sentRecords.isEmpty)
    #expect(chat.draft == "Quick status update")
    #expect(chat.attached.map(\.data) == [recorder.audioBytes])

    chat.draft = "Typed"
    chat.attached = []
    await fail()
    chat.editUntranscribed()
    #expect(note.phase == .idle && note.error == nil)
    #expect(chat.draft == "Typed")
    #expect(chat.attached.map(\.data) == [recorder.audioBytes])

    chat.attached = []
    await fail()
    note.discardUntranscribed()
    #expect(note.phase == .idle && note.error == nil)
    #expect(chat.attached.isEmpty && service.sentRecords.isEmpty)
}

@Test func voiceNoteCacheEvictsTheLeastRecentlyPlayedOverItsLimit() {
    var cache = VoiceNoteCache(limit: 10)
    cache.keep(Data(count: 4), for: "a")
    cache.keep(Data(count: 4), for: "b")
    #expect(cache.audio(for: "a")?.count == 4)
    cache.keep(Data(count: 4), for: "c")
    #expect(cache.names == ["a", "c"])
    #expect(cache.audio(for: "b") == nil)

    cache.keep(Data(count: 6), for: "a")
    #expect(cache.names == ["c", "a"] && cache.bytes == 10)
    cache.keep(Data(count: 11), for: "huge")
    #expect(cache.names == ["c", "a"])
}

@MainActor @Test func fetchedAudioIsBoundedAndDroppedWhenTheChatCloses() async {
    let recorder = FakeVoiceNoteService()
    let service = FakeService()
    let note = VoiceNoteModel(service: recorder, cache: VoiceNoteCache(limit: 10))
    let chat = ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, voiceNote: note)
    for name in ["voice-1s.m4a", "voice-2s.m4a", "voice-3s.m4a"] {
        service.filesByName[name] = Data(count: 4)
        await note.togglePlayback(filename: name, threadId: chat.id, chatService: service)
    }
    #expect(recorder.playCount == 3)
    #expect(note.audioCache.names == ["voice-2s.m4a", "voice-3s.m4a"])
    chat.close()
    #expect(note.audioCache.names.isEmpty)

    // A download that lands after the close isn't kept.
    let gate = AsyncStream.makeStream(of: Void.self)
    let fetching = TestFlag()
    service.pauseFile = { _ in
        fetching.mark()
        for await _ in gate.stream { break }
    }
    let late = Task { await note.togglePlayback(filename: "voice-1s.m4a", threadId: chat.id, chatService: service) }
    await waitUntil { fetching.isSet }
    chat.close()
    gate.continuation.finish()
    await late.value
    #expect(note.audioCache.names.isEmpty)
    #expect(recorder.playCount == 3)
}
