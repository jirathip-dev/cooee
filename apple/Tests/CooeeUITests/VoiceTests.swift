// End-to-end Wave 8 voice & bird audio/haptics tests: CallModel (VAD, pause, WhisperKit/Apple
// take, streaming TTS sentence chunking, barge-in hush), VoiceNoteModel (hold/cancel/lock/draft/
// send/playback), BirdFeedback (AHAP bundles + Rust PCM), AudioResampler + VAD, and still renders.
import AVFoundation
import CooeeFFI
import Foundation
import SwiftUI
import Testing
@testable import CooeeUI

/// Deterministic test double for `CallAudioService`.
final class FakeCallAudio: CallAudioService, @unchecked Sendable {
    private var continuation: AsyncStream<CallSignal>.Continuation?
    private let lock = NSLock()

    var started = false
    var startCount = 0
    var startError: Error?
    var stopped = false
    var resumeCount = 0
    var resumeError: Error?
    var muted = false
    var speaker = true
    var speakerError: Error?
    var replyPlaying = false
    var takeCalls: [(useWhisper: Bool, hasFolder: Bool, hints: [String])] = []
    var segmentTakeCalls = 0
    var nextTranscript = "How is Q2 looking?"
    var takeError: Error?
    var onTake: (@Sendable (Int) async throws -> String)?
    var onTakeSegment: (@Sendable (Int) async throws -> String)?
    var spokenLines: [SpokenLine] = []
    var discardCount = 0
    var hushCount = 0
    var holdSpeak: CheckedContinuation<Void, Never>?
    var blockSpeak = false

    init() {}

    func emit(_ signal: CallSignal) {
        let cont = lock.withLock { continuation }
        cont?.yield(signal)
    }

    func start(turns: TurnsConfig, speaker: Bool) async throws -> AsyncStream<CallSignal> {
        if let err = lock.withLock({ startError }) { throw err }
        let (stream, cont) = AsyncStream.makeStream(of: CallSignal.self)
        let previous: AsyncStream<CallSignal>.Continuation? = lock.withLock {
            let old = self.continuation
            self.continuation = cont
            self.started = true
            self.startCount += 1
            self.stopped = false
            self.replyPlaying = false
            self.speaker = speaker
            return old
        }
        previous?.finish()
        return stream
    }

    func stop() async {
        let cont: AsyncStream<CallSignal>.Continuation? = lock.withLock {
            self.stopped = true
            self.replyPlaying = false
            let c = self.continuation
            self.continuation = nil
            return c
        }
        cont?.finish()
    }

    func resume() async throws {
        let err: Error? = lock.withLock {
            self.resumeCount += 1
            return self.resumeError
        }
        if let err { throw err }
    }

    func setMuted(_ muted: Bool) async {
        lock.withLock { self.muted = muted }
    }

    func setSpeaker(_ enabled: Bool) async throws {
        let err: Error? = lock.withLock { speakerError }
        if let err { throw err }
        lock.withLock { self.speaker = enabled }
    }

    func setPlaying(_ playing: Bool) async {
        lock.withLock { self.replyPlaying = playing }
    }

    func take(useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String]) async throws -> String {
        let (index, handler, err, text): (Int, (@Sendable (Int) async throws -> String)?, Error?, String) =
            lock.withLock {
                let idx = takeCalls.count
                takeCalls.append((useWhisper, modelFolder != nil, hints))
                return (idx, onTake, takeError, nextTranscript)
            }
        if let handler { return try await handler(index) }
        if let err { throw err }
        return text
    }

    func takeSegment(useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String]) async throws -> String {
        let (index, handler): (Int, (@Sendable (Int) async throws -> String)?) = lock.withLock {
            let idx = segmentTakeCalls
            segmentTakeCalls += 1
            return (idx, onTakeSegment)
        }
        if let handler { return try await handler(index) }
        return try await take(useWhisper: useWhisper, modelFolder: modelFolder, locale: locale, hints: hints)
    }

    func discard() async {
        lock.withLock { discardCount += 1 }
    }

    func speak(_ line: SpokenLine) async throws {
        let shouldBlock: Bool = lock.withLock {
            spokenLines.append(line)
            return blockSpeak
        }
        if shouldBlock {
            await withCheckedContinuation { cont in
                lock.withLock { holdSpeak = cont }
            }
        }
    }

    func hush() async {
        let cont: CheckedContinuation<Void, Never>? = lock.withLock {
            hushCount += 1
            replyPlaying = false
            let c = holdSpeak
            holdSpeak = nil
            return c
        }
        cont?.resume()
    }
}

/// Deterministic test double for `VoiceNoteService`.
final class FakeVoiceNoteService: VoiceNoteService, @unchecked Sendable {
    var recording = false
    var startCount = 0
    var cancelled = 0
    var transcript = "Quick status update"
    var transcribeError: Error?
    var transcribed: [Data] = []
    var whileTranscribing: (@Sendable () async -> Void)?
    var audioBytes = Data("m4a-bytes".utf8)
    var durationSeconds: UInt32 = 5
    var playedBytes: [Data] = []
    var playCount = 0
    var pausePlayCount = 0
    var resumePlayCount = 0
    var stopPlayCount = 0
    var initialPlayProgress: Double = 0.5
    var pausedProgress: Double?
    var progressSink: (@Sendable (Double, Bool) -> Void)?
    var pauseStart: (@Sendable () async -> Void)?

    func startRecording(onLevel: @escaping @Sendable (Float) -> Void) async throws {
        startCount += 1
        if let pauseStart { await pauseStart() }
        recording = true
        onLevel(0.6)
    }

    func stopRecording() async throws -> VoiceNoteAudio {
        guard recording else { throw TranscribeError.emptyAudio }
        recording = false
        return VoiceNoteAudio(data: audioBytes, seconds: durationSeconds)
    }

    func cancelRecording() async {
        recording = false
        cancelled += 1
    }

    func transcribe(m4aData: Data, locale: Locale) async throws -> String {
        transcribed.append(m4aData)
        await whileTranscribing?()
        if let transcribeError { throw transcribeError }
        return transcript
    }

    func play(data: Data, onProgress: @escaping @Sendable (Double, Bool) -> Void) async throws {
        playCount += 1
        playedBytes.append(data)
        pausedProgress = initialPlayProgress
        progressSink = onProgress
        onProgress(initialPlayProgress, true)
    }

    func pausePlayback() async {
        pausePlayCount += 1
        progressSink = nil
    }

    func resumePlayback(onProgress: @escaping @Sendable (Double, Bool) -> Void) async throws -> Bool {
        guard let progress = pausedProgress else { return false }
        resumePlayCount += 1
        progressSink = onProgress
        onProgress(progress, true)
        return true
    }

    func emitProgress(_ progress: Double, stillPlaying: Bool) {
        pausedProgress = stillPlaying ? progress : nil
        progressSink?(progress, stillPlaying)
    }

    func stopPlayback() async {
        stopPlayCount += 1
        pausedProgress = nil
        progressSink = nil
    }
}

private final class FakeKokoro: KokoroRuntime, @unchecked Sendable {
    let fail: Bool
    private let lock = NSLock()
    private var voices: [String] = []

    init(fail: Bool) { self.fail = fail }

    var requestedVoices: [String] { lock.withLock { voices } }

    func synthesize(text: String, voice: String, language: String) -> AsyncThrowingStream<AudioChunk, Error> {
        lock.withLock { voices.append(voice) }
        return AsyncThrowingStream { cont in
            if fail {
                cont.finish(throwing: URLError(.cannotConnectToHost))
            } else {
                cont.yield(AudioChunk(samples: [0.1, -0.1, 0.2, -0.2], sampleRate: 24_000))
                cont.finish()
            }
        }
    }
}

private struct FakeSystemSynth: SpeechSynthesizer {
    func synthesize(_ line: SpokenLine) -> AsyncThrowingStream<AudioChunk, Error> {
        AsyncThrowingStream { cont in
            cont.yield(AudioChunk(samples: [0.5, 0.5], sampleRate: 16_000))
            cont.finish()
        }
    }
}

private final class FakeWhisperRuntime: WhisperRuntime, @unchecked Sendable {
    let reply: String
    private let lock = NSLock()
    private var languages: [String?] = []

    init(reply: String) { self.reply = reply }

    var capturedLanguages: [String?] { lock.withLock { languages } }

    func transcribe(samples16k: [Float], modelFolder: URL, language: String?, hints: [String]) async throws -> String {
        lock.withLock { languages.append(language) }
        return hints.isEmpty ? reply : "\(reply):\(hints.joined(separator: ","))"
    }
}

private actor ConstantDetector: SpeechDetector {
    let prob: Float
    init(prob: Float) { self.prob = prob }
    func reset() async {}
    func score(frame16k: [Float]) async -> Float { prob }
}

private struct FakeAppleTranscriber: SpeechTranscriber {
    let reply: String
    func transcribe(samples16k: [Float], locale: Locale, hints: [String]) async throws -> String { reply }
}

private final class FakeDictationService: DictationService, @unchecked Sendable {
    var startCount = 0
    var startedHints: [String] = []
    var stoppedCount = 0
    var startError: Error?
    var pauseStart: (@Sendable () async -> Void)?
    var handler: (@Sendable (DictationSignal) -> Void)?

    func start(locale: Locale, hints: [String], onSignal: @escaping @Sendable (DictationSignal) -> Void) async throws {
        startCount += 1
        if let pauseStart { await pauseStart() }
        if let startError { throw startError }
        startedHints = hints
        handler = onSignal
    }

    func stop() async {
        stoppedCount += 1
        handler = nil
    }
}

@MainActor
func waitUntil(_ condition: () -> Bool, maxYields: Int = 500) async {
    for _ in 0..<maxYields where !condition() {
        await Task.yield()
    }
}

@MainActor @Test func callTurnTakesUtteranceStreamsTtsAndHushesOnBargeIn() async throws {
    let tmpRoot = FileManager.default.temporaryDirectory.appendingPathComponent("cooee-speech-test-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: tmpRoot) }

    let store = SpeechModelStore(root: tmpRoot)
    var catalog = try await FixtureService().speechCatalog()
    catalog.pauseMs = 300
    _ = try await store.markFetched(variant: catalog.models[0])

    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, store: store, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    service.customCatalog = catalog
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()
    #expect(call.active)
    #expect(fakeAudio.started)

    // User speaks, then pauses -> engine schedules pause -> take(useWhisper: true) -> service.say.
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { !fakeAudio.takeCalls.isEmpty && !service.spoken.isEmpty }
    try #require(fakeAudio.takeCalls.count == 1)
    #expect(fakeAudio.takeCalls[0].useWhisper)
    #expect(fakeAudio.takeCalls[0].hasFolder)
    #expect(fakeAudio.takeCalls[0].hints.contains("Kestrel"))
    #expect(service.spoken == ["How is Q2 looking?"])

    // Streaming `.text` deltas chunk sentences into TTS before the final agent item arrives.
    fakeAudio.blockSpeak = true
    chat.apply(.text(text: "Revenue rose 12%. "))
    await waitUntil { !fakeAudio.spokenLines.isEmpty }
    #expect(fakeAudio.spokenLines.count == 1)
    #expect(fakeAudio.spokenLines[0].text == "Revenue rose 12%.")
    #expect(call.snapshot.playing)
    #expect(call.mood == .speaking)

    // Barge-in: VAD speech immediately hushes active playback and suppresses late deltas.
    let hushBefore = fakeAudio.hushCount
    fakeAudio.emit(.vad(.speech))
    await waitUntil { fakeAudio.hushCount > hushBefore && call.snapshot.speaking }
    #expect(fakeAudio.hushCount > hushBefore)
    #expect(call.snapshot.speaking)
    #expect(call.speakingLine.isEmpty)

    chat.apply(.text(text: "Late text after barge-in. "))
    for _ in 0..<5 { await Task.yield() }
    #expect(fakeAudio.spokenLines.count == 1)

    // Controls: mute, speaker, minimize/reopen, end.
    await call.toggleMute()
    #expect(call.muted && fakeAudio.muted)
    await call.toggleSpeaker()
    #expect(!call.speaker && !fakeAudio.speaker)
    call.minimize()
    #expect(call.minimized)
    call.reopen()
    #expect(!call.minimized)

    await call.end()
    #expect(!call.active && fakeAudio.stopped)
}

@MainActor @Test func voiceNoteGestureLifecycleDraftSendAndPlayback() async throws {
    let fakeRecorder = FakeVoiceNoteService()
    let noteModel = VoiceNoteModel(service: fakeRecorder)
    let service = FakeService()
    let chat = ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, voiceNote: noteModel)

    // Hold -> slide left cancels via Rust voiceNoteSlide.
    await noteModel.beginHold()
    #expect(noteModel.phase == .holding)
    await noteModel.updateDrag(CGSize(width: -110, height: 0))
    #expect(noteModel.phase == .idle)
    #expect(fakeRecorder.cancelled == 1)

    // Hold -> slide up locks -> stopToDraft attaches .m4a and fills draft.
    await noteModel.beginHold()
    await noteModel.updateDrag(CGSize(width: 0, height: -85))
    #expect(noteModel.phase == .locked)
    await noteModel.stopToDraft { transcript, audio in
        chat.attachVoiceNote(transcript: transcript, audio: audio)
    }
    #expect(noteModel.phase == .idle)
    #expect(chat.draft == "Quick status update")
    #expect(chat.attached.count == 1)
    #expect(chat.attached[0].name == "voice-5s.m4a")
    #expect(parseVoiceNote(filename: chat.attached[0].name)?.seconds == 5)

    // Hold -> lock -> sendLocked sends attachment + transcript.
    chat.draft = ""
    chat.attached = []
    await noteModel.beginHold()
    await noteModel.updateDrag(CGSize(width: 0, height: -90))
    await noteModel.sendLocked { transcript, audio in
        await chat.sendVoiceNote(transcript: transcript, audio: audio)
    }
    #expect(service.sentRecords.count == 1)
    #expect(service.sentRecords[0].text == "Quick status update")
    #expect(service.sentRecords[0].files.first?.name == "voice-5s.m4a")

    // Bubble playback fetches via ChatService.file once, caches, pauses in place, and resumes cleanly.
    let remoteName = "1700000000-0-voice-8s.m4a"
    service.filesByName[remoteName] = Data("remote-audio".utf8)
    await noteModel.togglePlayback(filename: remoteName, threadId: "t-analyst", chatService: service)
    await waitUntil { noteModel.playbackProgress == 0.5 }
    #expect(noteModel.playingFile == remoteName)
    #expect(fakeRecorder.playedBytes.last == Data("remote-audio".utf8))
    await noteModel.togglePlayback(filename: remoteName, threadId: "t-analyst", chatService: service)
    #expect(noteModel.playingFile == nil)
    #expect(noteModel.pausedFile == remoteName)
    #expect(noteModel.progress(for: remoteName) == 0.5)
    #expect(fakeRecorder.pausePlayCount == 1)
    await noteModel.stopPlayback()
    #expect(noteModel.pausedFile == nil)
    #expect(noteModel.progress(for: remoteName) == 0)
    #expect(fakeRecorder.stopPlayCount >= 1)
}

@Test func birdFeedbackBundlesAhapAssetsAndSynthesizesRustAudio() async throws {
    let pokeURL = try #require(LiveBirdFeedback.ahapURL(for: .pokeAhap))
    let petURL = try #require(LiveBirdFeedback.ahapURL(for: .petStartAhap))
    let pokeJson = try JSONSerialization.jsonObject(with: Data(contentsOf: pokeURL)) as? [String: Any]
    let petJson = try JSONSerialization.jsonObject(with: Data(contentsOf: petURL)) as? [String: Any]
    #expect(pokeJson?["Pattern"] != nil)
    #expect(petJson?["Pattern"] != nil)

    let chirp = try #require(synthesizeBirdSound(species: .galah, colorway: 0, touch: .poke))
    #expect(chirp.sampleRate == 44_100)
    #expect(chirp.samples.count > 1_000)
    #expect(birdHapticCue(touch: .poke) == .pokeAhap)
    #expect(birdHapticCue(touch: .petBegan) == .petStartAhap)
    #expect(birdHapticCue(touch: .petEnded) == .petStop)

    let feedback = LiveBirdFeedback(soundEnabled: false)
    await feedback.react(species: .kookaburra, colorway: 1, touch: .poke)
}

@Test func audioResamplerVadAndSynthesizerFallbacksWorkOffMainActor() async throws {
    let fmt48 = try #require(AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 48_000, channels: 1, interleaved: false))
    let buf = try #require(AVAudioPCMBuffer(pcmFormat: fmt48, frameCapacity: 1_536))
    buf.frameLength = 1_536
    let ptr = try #require(buf.floatChannelData?[0])
    for i in 0..<1_536 {
        ptr[i] = 0.25 * sin(2 * .pi * 440 * Float(i) / 48_000)
    }
    let resampler = AudioResampler()
    let (samples16k, rms) = resampler.convert(buf)
    #expect(samples16k.count >= 480 && samples16k.count <= 540)
    #expect(rms > 0.1)

    let detector = AdaptiveEnergyDetector()
    let quietScore = await detector.score(frame16k: [Float](repeating: 0.001, count: 512))
    let speechScore = await detector.score(frame16k: Array(samples16k.prefix(512)))
    #expect(quietScore < 0.2)
    #expect(speechScore > 0.5)

    // Kokoro routes English to KokoroRuntime, Thai and errors to System fallback.
    let synth = KokoroSynthesizer(kokoro: FakeKokoro(fail: false), fallback: FakeSystemSynth())
    var enChunks: [AudioChunk] = []
    for try await c in synth.synthesize(SpokenLine(text: "Hello", language: "en", engine: .kokoro, voice: "af_heart")) {
        enChunks.append(c)
    }
    #expect(enChunks.first?.sampleRate == 24_000)

    var thChunks: [AudioChunk] = []
    for try await c in synth.synthesize(SpokenLine(text: "สวัสดี", language: "th", engine: .kokoro, voice: "af_heart")) {
        thChunks.append(c)
    }
    #expect(thChunks.first?.sampleRate == 16_000)

    let failingSynth = KokoroSynthesizer(kokoro: FakeKokoro(fail: true), fallback: FakeSystemSynth())
    var fallbackChunks: [AudioChunk] = []
    for try await c in failingSynth.synthesize(SpokenLine(text: "Hi", language: "en", engine: .kokoro, voice: "af_heart")) {
        fallbackChunks.append(c)
    }
    #expect(fallbackChunks.first?.sampleRate == 16_000)

    // WhisperKitTranscriber uses WhisperRuntime when modelFolder exists, Apple fallback otherwise.
    let tmpDir = FileManager.default.temporaryDirectory.appendingPathComponent("whisper-test-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: tmpDir) }
    let pcm = [Float](repeating: 0.1, count: 3_200)
    let wkt = WhisperKitTranscriber(
        runtime: FakeWhisperRuntime(reply: "from whisper"), modelFolder: tmpDir,
        fallback: FakeAppleTranscriber(reply: "from apple"))
    #expect(
        try await wkt.transcribe(samples16k: pcm, locale: Locale(identifier: "en_US"), hints: ["Kestrel", "Alex"])
            == "from whisper:Kestrel,Alex")

    let wktFallback = WhisperKitTranscriber(
        runtime: FakeWhisperRuntime(reply: "from whisper"), modelFolder: nil,
        fallback: FakeAppleTranscriber(reply: "from apple"))
    #expect(try await wktFallback.transcribe(samples16k: pcm, locale: Locale(identifier: "en_US")) == "from apple")
}

@MainActor @Test func dictationModelDrivesRustReducerForStopAndSend() async throws {
    let fakeDict = FakeDictationService()
    let dictation = DictationModel(service: fakeDict)
    let service = FakeService()
    let chat = ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, dictation: dictation)

    // Start -> hear -> Stop discards without sending.
    await chat.startDictation()
    #expect(dictation.active)
    #expect(fakeDict.startedHints.contains("Kestrel"))
    fakeDict.handler?(.rms(0.25))
    fakeDict.handler?(.heard(settled: "Draft", pending: "thought"))
    await waitUntil { dictation.text == "Draft thought" && dictation.level > 0 }
    #expect(dictation.text == "Draft thought")
    #expect(dictation.level > 0)
    await dictation.stop()
    #expect(!dictation.active)
    #expect(service.sent.isEmpty)

    // Start -> hear -> Send delivers transcript via ChatService.send.
    await chat.startDictation()
    fakeDict.handler?(.heard(settled: "Send", pending: "now"))
    await waitUntil { dictation.text == "Send now" }
    await dictation.send { await chat.sendDictation($0) }
    #expect(!dictation.active)
    #expect(service.sent == ["Send now"])
}

@MainActor @Test func callFlushOnlySingleSentenceReplySetsPlayingAndStopsOnBargeIn() async throws {
    let fakeAudio = FakeCallAudio()
    fakeAudio.blockSpeak = true
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()
    // Single-sentence delta without trailing space stays buffered in SentenceChunker until flush.
    chat.apply(.text(text: "Revenue rose 12%."))
    #expect(fakeAudio.spokenLines.isEmpty)
    #expect(!call.snapshot.playing)

    // Final agent item flushes the single sentence -> engine marks playing and bird mood is .speaking.
    chat.apply(.item(item: Fixtures.item(99, .agent(text: "Revenue rose 12%."))))
    await waitUntil { !fakeAudio.spokenLines.isEmpty }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Revenue rose 12%."])
    #expect(call.snapshot.playing)
    #expect(call.mood == .speaking)

    // Barge-in speech immediately stops the flushed reply.
    let hushBefore = fakeAudio.hushCount
    fakeAudio.emit(.vad(.speech))
    await waitUntil { fakeAudio.hushCount > hushBefore && !call.snapshot.playing }
    #expect(fakeAudio.hushCount > hushBefore)
    #expect(!call.snapshot.playing)
    #expect(call.snapshot.speaking)
    #expect(call.speakingLine.isEmpty)

    await call.end()
}

@MainActor @Test func callRecoversFromFailureAndIgnoresEmptyOrNoSpeechResults() async throws {
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()

    // Empty audio and Apple Speech's "No speech detected" (1110) are ignored without setting failure.
    fakeAudio.takeError = TranscribeError.emptyAudio
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.takeCalls.count == 1 && !call.transcribing }
    #expect(call.snapshot.failure == nil)
    #expect(service.spoken.isEmpty)

    fakeAudio.takeError = NSError(
        domain: "kAFAssistantErrorDomain", code: 1110, userInfo: [NSLocalizedDescriptionKey: "No speech detected"])
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.takeCalls.count == 2 && !call.transcribing }
    #expect(call.snapshot.failure == nil)
    #expect(service.spoken.isEmpty)

    // A real transcription failure surfaces in snapshot.failure, and the next speech turn recovers cleanly.
    fakeAudio.takeError = TranscribeError.failed("Recognizer busy")
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.takeCalls.count == 3 && call.snapshot.failure != nil }
    #expect(call.snapshot.failure == "Recognizer busy")

    fakeAudio.takeError = nil
    fakeAudio.nextTranscript = "Recovered turn"
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken == ["Recovered turn"] }
    #expect(call.snapshot.failure == nil)
    #expect(service.spoken == ["Recovered turn"])

    await call.end()
}

final class TestFlag: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false
    func mark() { lock.withLock { value = true } }
    var isSet: Bool { lock.withLock { value } }
}

@MainActor @Test func callQueuesWhenWorkingSyncsInterruptedAndGuardsDoubleStart() async throws {
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let gate = AsyncStream.makeStream(of: Void.self)
    let catalogStarted = TestFlag()
    service.pauseCatalog = {
        catalogStarted.mark()
        for await _ in gate.stream { break }
    }
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    // Double-tap while loadCatalog is in flight only starts audio once.
    let firstStart = Task { await chat.startCall() }
    await waitUntil { catalogStarted.isSet }
    let secondStart = Task { await chat.startCall() }
    gate.continuation.yield(())
    gate.continuation.finish()
    await firstStart.value
    await secondStart.value
    #expect(call.active)
    #expect(fakeAudio.startCount == 1)

    // Voice turn while persona is working passes queue: true; when idle passes queue: false.
    chat.apply(
        .state(
            turn: TurnState(
                text: "", state: "working", note: nil, context: nil, capabilities: nil, effort: nil, policy: nil)))
    fakeAudio.nextTranscript = "Queued question"
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spokenCalls.count == 1 }
    #expect(service.spokenCalls[0].text == "Queued question")
    #expect(service.spokenCalls[0].queue == true)

    chat.apply(.state(turn: .idle))
    fakeAudio.nextTranscript = "Direct question"
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spokenCalls.count == 2 }
    #expect(service.spokenCalls[1].text == "Direct question")
    #expect(service.spokenCalls[1].queue == false)

    // System audio interruption hushes playback and clears engine playing state.
    fakeAudio.blockSpeak = true
    chat.apply(.text(text: "Interrupted sentence. "))
    await waitUntil { call.snapshot.playing }
    let hushBefore = fakeAudio.hushCount
    fakeAudio.emit(.interrupted)
    await waitUntil { !call.snapshot.playing && fakeAudio.hushCount > hushBefore }
    #expect(!call.snapshot.playing)
    #expect(call.mood == .idle)

    await call.end()
}

@MainActor @Test func voiceNoteQuickTapDuringStartRecordingNeverLeavesMicActive() async throws {
    let fakeRecorder = FakeVoiceNoteService()
    let gate = AsyncStream.makeStream(of: Void.self)
    let enteredStart = TestFlag()
    fakeRecorder.pauseStart = {
        enteredStart.mark()
        for await _ in gate.stream { break }
    }
    let noteModel = VoiceNoteModel(service: fakeRecorder)

    let holdTask = Task { await noteModel.beginHold() }
    await waitUntil { enteredStart.isSet }
    #expect(noteModel.phase == .holding)

    // Release arrives before startRecording resumes: stopRecording throws emptyAudio, phase returns to .idle.
    var delivered = false
    await noteModel.releaseHold { _, _ in delivered = true }
    #expect(!delivered)
    #expect(noteModel.phase == .idle)

    // Now startRecording resumes; model must cancel it immediately so the mic is not left active.
    gate.continuation.yield(())
    gate.continuation.finish()
    await holdTask.value
    #expect(noteModel.phase == .idle)
    #expect(!fakeRecorder.recording)
    #expect(fakeRecorder.cancelled >= 1)
}

@Test func liveDictationServiceRequestsSpeechAuthorizationBeforeStarting() async throws {
    let requested = TestFlag()
    let service = LiveDictationService(
        requestMicPermission: { true },
        requestAuth: {
            requested.mark()
            return false
        })
    do {
        try await service.start(locale: Locale(identifier: "en_US"), hints: [], onSignal: { _ in })
        Issue.record("expected TranscribeError.unauthorized")
    } catch TranscribeError.unauthorized {
        #expect(requested.isSet)
    }
}

@MainActor @Test func secondCallOnSameChatReceivesSpeechAfterEndingFirstCall() async throws {
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    // First call: start -> speech -> silence -> transcript delivered -> end.
    await chat.startCall()
    #expect(call.active)
    fakeAudio.nextTranscript = "First call hello"
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken == ["First call hello"] }
    #expect(service.spoken == ["First call hello"])

    await call.end()
    #expect(!call.active && fakeAudio.stopped)

    // Second call on the same chat must receive signals on a fresh stream (not be deaf).
    await chat.startCall()
    #expect(call.active)
    #expect(fakeAudio.startCount == 2)
    fakeAudio.nextTranscript = "Second call works"
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken == ["First call hello", "Second call works"] }
    #expect(service.spoken == ["First call hello", "Second call works"])
    #expect(fakeAudio.takeCalls.count == 2)

    await call.end()
}

@MainActor @Test func switchingOrClosingChatEndsCallStopsDictationAndCancelsVoiceNote() async throws {
    let service = FakeService()
    let app = AppModel(service: service)
    let otherRow = try #require(Fixtures.sessions.rows.last)

    // 1. Switching chats ends an active live call.
    let fakeAudio = FakeCallAudio()
    let callChat = ChatModel(
        id: "t-call", title: "Kestrel", persona: Fixtures.analyst, service: service,
        call: CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() }))
    app.chat = callChat
    await callChat.startCall()
    #expect(callChat.call.active)
    app.open(otherRow)
    #expect(!callChat.call.active)
    await waitUntil { fakeAudio.stopped }
    #expect(fakeAudio.stopped)

    // 2. Switching chats stops active dictation.
    let fakeDict = FakeDictationService()
    let dictChat = ChatModel(
        id: "t-dict", title: "Kestrel", persona: Fixtures.analyst, service: service,
        dictation: DictationModel(service: fakeDict))
    app.chat = dictChat
    await dictChat.startDictation()
    #expect(dictChat.dictation.active)
    app.open(otherRow)
    #expect(!dictChat.dictation.active)
    await waitUntil { fakeDict.stoppedCount >= 1 }
    #expect(fakeDict.stoppedCount >= 1)

    // 3. Switching chats cancels active voice-note recording and stops voice-note playback.
    let fakeRecorder = FakeVoiceNoteService()
    let noteModel = VoiceNoteModel(service: fakeRecorder)
    let noteChat = ChatModel(
        id: "t-note", title: "Kestrel", persona: Fixtures.analyst, service: service, voiceNote: noteModel)
    app.chat = noteChat
    await noteModel.beginHold()
    #expect(noteModel.isRecording)
    app.open(otherRow)
    #expect(noteModel.phase == .idle)
    await waitUntil { fakeRecorder.cancelled >= 1 }
    #expect(fakeRecorder.cancelled >= 1)

    app.chat = noteChat
    noteModel.cacheAudio(Data("cached".utf8), for: "voice-3s.m4a")
    await noteModel.togglePlayback(filename: "voice-3s.m4a", threadId: "t-note", chatService: service)
    #expect(noteModel.playingFile == "voice-3s.m4a")
    app.open(otherRow)
    #expect(noteModel.playingFile == nil)
    #expect(noteModel.pausedFile == nil)
    await waitUntil { fakeRecorder.stopPlayCount >= 1 }
    #expect(fakeRecorder.stopPlayCount >= 1)
}

@MainActor @Test func interruptedReplyIsNotSpokenAgainAfterUserStopsSpeaking() async throws {
    let fakeAudio = FakeCallAudio()
    fakeAudio.blockSpeak = true
    fakeAudio.takeError = TranscribeError.emptyAudio
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()

    // Agent begins streaming a reply.
    chat.apply(.text(text: "Sentence one. "))
    await waitUntil { fakeAudio.spokenLines.count == 1 && call.snapshot.playing }

    // User barges in, then stops speaking BEFORE the interrupted reply finishes arriving.
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking && !call.snapshot.playing }
    fakeAudio.emit(.vad(.silence))
    await waitUntil { !call.snapshot.speaking && fakeAudio.takeCalls.count == 1 && !call.transcribing }
    #expect(!call.snapshot.speaking)

    // Remaining deltas and the final item of the interrupted reply must NOT be spoken again.
    chat.apply(.text(text: "Sentence two. "))
    chat.apply(.item(item: Fixtures.item(101, .agent(text: "Sentence one. Sentence two."))))
    for _ in 0..<10 { await Task.yield() }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Sentence one."])
    #expect(!call.snapshot.playing)

    // The next fresh reply after the interrupted one plays normally.
    fakeAudio.blockSpeak = false
    chat.apply(.text(text: "Fresh answer. "))
    chat.apply(.item(item: Fixtures.item(102, .agent(text: "Fresh answer."))))
    await waitUntil { fakeAudio.spokenLines.count == 2 }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Sentence one.", "Fresh answer."])

    await call.end()
}

@MainActor @Test func streamingReplyKeepsPlayingActiveBetweenSentencesToPreserveBargeInThreshold() async throws {
    let fakeAudio = FakeCallAudio()
    fakeAudio.blockSpeak = false
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()

    // Sentence 1 finishes playing quickly while the agent is still streaming sentence 2.
    chat.apply(.text(text: "First sentence. "))
    await waitUntil { fakeAudio.spokenLines.count == 1 && call.speakingLine.isEmpty && fakeAudio.replyPlaying }
    #expect(call.snapshot.playing)
    #expect(fakeAudio.replyPlaying)

    // Sentence 2 arrives and plays; playing stays true until the final reply item lands and drains.
    chat.apply(.text(text: "Second sentence. "))
    await waitUntil { fakeAudio.spokenLines.count == 2 && call.speakingLine.isEmpty }
    #expect(call.snapshot.playing)
    #expect(fakeAudio.replyPlaying)

    chat.apply(.item(item: Fixtures.item(103, .agent(text: "First sentence. Second sentence."))))
    await waitUntil { !call.snapshot.playing && !fakeAudio.replyPlaying }
    #expect(!call.snapshot.playing)
    #expect(!fakeAudio.replyPlaying)

    await call.end()
}

@MainActor @Test func slowFirstTranscriptionIsNotDroppedWhenSecondTakeStarts() async throws {
    let fakeAudio = FakeCallAudio()
    let firstGate = AsyncStream.makeStream(of: Void.self)
    let thirdGate = AsyncStream.makeStream(of: Void.self)
    fakeAudio.onTake = { index in
        switch index {
        case 0:
            for await _ in firstGate.stream { break }
            return "first thing"
        case 1:
            return "second thing"
        default:
            for await _ in thirdGate.stream { break }
            return "muted thing"
        }
    }
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()

    // Take 1 starts and blocks inside slow transcription; take 2 arrives and completes fast.
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.takeCalls.count == 1 && call.transcribing }

    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.takeCalls.count == 2 }
    for _ in 0..<10 { await Task.yield() }
    #expect(service.spoken.isEmpty)
    #expect(call.transcribing)

    // Releasing take 1 delivers both utterances in chronological order.
    firstGate.continuation.yield(())
    firstGate.continuation.finish()
    await waitUntil { service.spoken.count == 2 && !call.transcribing }
    #expect(service.spoken == ["first thing", "second thing"])

    // Mute must discard any in-flight take.
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.takeCalls.count == 3 && call.transcribing }
    await call.toggleMute()
    #expect(!call.transcribing)
    thirdGate.continuation.yield(())
    thirdGate.continuation.finish()
    for _ in 0..<10 { await Task.yield() }
    #expect(service.spoken == ["first thing", "second thing"])

    await call.end()
}

@MainActor @Test func restartingCallDuringStartupStartsCleanlyAfterClose() async throws {
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let firstCatalogGate = AsyncStream.makeStream(of: Void.self)
    let firstCatalogStarted = TestFlag()
    service.pauseCatalog = {
        firstCatalogStarted.mark()
        for await _ in firstCatalogGate.stream { break }
    }
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    // First start() suspends while loading the catalog.
    let staleStart = Task { await chat.startCall() }
    await waitUntil { firstCatalogStarted.isSet }

    // Closing and immediately restarting must not be blocked by the stale start().
    chat.close()
    service.pauseCatalog = nil
    await chat.startCall()
    #expect(call.active)
    #expect(fakeAudio.startCount == 1)

    // Releasing the stale first start() must not tear down or overwrite the active call.
    firstCatalogGate.continuation.yield(())
    firstCatalogGate.continuation.finish()
    await staleStart.value
    #expect(call.active)
    #expect(fakeAudio.startCount == 1)

    fakeAudio.nextTranscript = "Restarted cleanly"
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken == ["Restarted cleanly"] }
    #expect(service.spoken == ["Restarted cleanly"])

    await call.end()
}

@MainActor @Test func muteResetsAcrossCallsInLiveAudioEngineAndCallModel() async throws {
    // LiveCallAudioEngine directly: muting in call 1 must not carry into call 2.
    let engine = LiveCallAudioEngine(
        session: AudioSessionController(),
        detector: ConstantDetector(prob: 0.95),
        synthesizer: FakeSystemSynth(),
        whisperRuntime: nil,
        appleFallback: FakeAppleTranscriber(reply: "ok")
    )
    let turns = defaultTurns(pauseMs: 300)
    let firstStream = await engine.beginTestSession(turns: turns)
    await engine.setMuted(true)
    #expect(await engine.currentMuted())
    // While muted, loud frames must be ignored (no .vad(.speech) emitted).
    await engine.ingestForTesting([Float](repeating: 0.5, count: 512 * 10))
    await engine.stop()
    #expect(!(await engine.currentMuted()))
    var firstSawSpeech = false
    for await signal in firstStream {
        if case .vad(.speech) = signal { firstSawSpeech = true }
    }
    #expect(!firstSawSpeech)

    // Second call session starts unmuted and immediately detects speech frames.
    let secondStream = await engine.beginTestSession(turns: turns)
    #expect(!(await engine.currentMuted()))
    await engine.ingestForTesting([Float](repeating: 0.5, count: 512 * 10))
    await engine.stop()
    var secondSawSpeech = false
    for await signal in secondStream {
        if case .vad(.speech) = signal { secondSawSpeech = true }
    }
    #expect(secondSawSpeech)

    // CallModel also starts unmuted on a fresh call even after muting the previous call.
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)
    await chat.startCall()
    await call.toggleMute()
    #expect(call.muted && fakeAudio.muted)
    await call.end()

    await chat.startCall()
    #expect(call.active)
    #expect(!call.muted && !fakeAudio.muted)
    await call.end()
}

@MainActor @Test func kokoroVoiceIdStripsCatalogPrefixInCallModelAndSynthesizer() async throws {
    // KokoroSynthesizer strips `kokoro-` prefix before calling KokoroRuntime.
    let fakeKokoro = FakeKokoro(fail: false)
    let synth = KokoroSynthesizer(kokoro: fakeKokoro, fallback: FakeSystemSynth())
    for raw in ["kokoro-af_heart", "kokoro-af_bella", "af_heart"] {
        var rates: [Double] = []
        for try await chunk in synth.synthesize(SpokenLine(text: "Hello", language: "en", engine: .kokoro, voice: raw)) {
            rates.append(chunk.sampleRate)
        }
        #expect(rates == [24_000])
    }
    #expect(fakeKokoro.requestedVoices == ["af_heart", "af_bella", "af_heart"])

    // CallModel normalizes catalog defaultVoice (`kokoro-af_heart`) when preparing SpokenLines.
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()
    chat.apply(.text(text: "Markets are steady. "))
    await waitUntil { fakeAudio.spokenLines.count == 1 }
    #expect(fakeAudio.spokenLines[0].engine == .kokoro)
    #expect(fakeAudio.spokenLines[0].voice == "af_heart")
    await call.end()
}

@MainActor @Test func audioInterruptionResumesEngineAndContinuesCall() async throws {
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }

    // Phone call / Siri interrupts while user was speaking, then ends -> engine resumes cleanly.
    fakeAudio.emit(.interrupted)
    await waitUntil { !call.snapshot.speaking }
    #expect(call.active)

    fakeAudio.emit(.resumed)
    await waitUntil { fakeAudio.resumeCount == 1 }
    #expect(fakeAudio.resumeCount == 1)
    #expect(call.snapshot.failure == nil)

    // Subsequent speech turn and reply continue working normally.
    fakeAudio.nextTranscript = "Back on the call"
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken == ["Back on the call"] }
    #expect(service.spoken == ["Back on the call"])

    // If resume() fails, CallModel surfaces the failure instead of silently going deaf.
    fakeAudio.resumeError = TranscribeError.failed("Audio device busy")
    fakeAudio.emit(.resumed)
    await waitUntil { fakeAudio.resumeCount == 2 && call.snapshot.failure != nil }
    #expect(call.snapshot.failure == "Audio device busy")

    await call.end()
}

@MainActor @Test func voiceNoteSynchronousQuickTapCancelsBeforeStartTaskRuns() async throws {
    let fakeRecorder = FakeVoiceNoteService()
    let noteModel = VoiceNoteModel(service: fakeRecorder)
    var delivered = false

    // Synchronous press + immediate release in the same runloop turn (no await/yield between them).
    noteModel.startHoldGesture()
    #expect(noteModel.phase == .holding)
    noteModel.endHoldGesture { _, _ in delivered = true }
    #expect(noteModel.phase == .idle)

    for _ in 0..<10 { await Task.yield() }
    #expect(noteModel.phase == .idle)
    #expect(!fakeRecorder.recording)
    #expect(fakeRecorder.startCount == 0)
    #expect(noteModel.error == nil)
    #expect(!delivered)

    // System drag cancellation while holding tears down cleanly too.
    noteModel.startHoldGesture()
    #expect(noteModel.phase == .holding)
    noteModel.cancelHoldGesture()
    #expect(noteModel.phase == .idle)
    for _ in 0..<10 { await Task.yield() }
    #expect(!fakeRecorder.recording)
    #expect(fakeRecorder.cancelled >= 1)
}

@MainActor @Test func cancelledTurnResetsSentenceChunkerBeforeNextReply() async throws {
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()

    // Partial sentence streamed, then turn cancelled (returns to idle without an agent item).
    chat.apply(
        .state(
            turn: TurnState(
                text: "", state: "working", note: nil, context: nil, capabilities: nil, effort: nil, policy: nil)))
    chat.apply(.text(text: "Half a cancelled"))
    #expect(fakeAudio.spokenLines.isEmpty)
    chat.apply(.state(turn: .idle))

    // Next reply must NOT inherit the leftover half-sentence from the cancelled turn.
    chat.apply(.text(text: "Fresh answer. "))
    chat.apply(.item(item: Fixtures.item(201, .agent(text: "Fresh answer."))))
    await waitUntil { fakeAudio.spokenLines.count == 1 }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Fresh answer."])

    // If an earlier sentence streamed before cancellation, a non-streamed next reply must still speak.
    chat.apply(.text(text: "Aborted intro. "))
    await waitUntil { fakeAudio.spokenLines.count == 2 }
    chat.apply(.text(text: "dangling fragment"))
    chat.apply(.state(turn: .idle))

    chat.apply(.item(item: Fixtures.item(202, .agent(text: "Direct next reply."))))
    await waitUntil { fakeAudio.spokenLines.count == 3 }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Fresh answer.", "Aborted intro.", "Direct next reply."])

    await call.end()
}

@Test func audioSessionControllerProtectsLiveCallFromVoiceNotesDictationAndPlayback() async throws {
    let controller = AudioSessionController()

    // Live call takes primary ownership.
    try await controller.configureForCall(speaker: true)
    #expect(await controller.mode == .call(speaker: true))

    // Voice note recording, dictation, and bubble playback must NOT switch mode or deactivate the call.
    try await controller.configureForRecording(owner: .recording)
    #expect(await controller.mode == .call(speaker: true))
    await controller.deactivate(owner: .recording)
    #expect(await controller.mode == .call(speaker: true))
    #expect(await controller.deactivateCount == 0)

    try await controller.configureForRecording(owner: .dictation)
    #expect(await controller.mode == .call(speaker: true))
    await controller.deactivate(owner: .dictation)
    #expect(await controller.mode == .call(speaker: true))
    #expect(await controller.deactivateCount == 0)

    try await controller.configureForPlayback(owner: .playback)
    #expect(await controller.mode == .call(speaker: true))
    await controller.deactivate(owner: .playback)
    #expect(await controller.mode == .call(speaker: true))
    #expect(await controller.deactivateCount == 0)

    // Ending the call finally deactivates the session once no owners remain.
    await controller.deactivate(owner: .call)
    #expect(await controller.mode == .inactive)
    #expect(await controller.deactivateCount == 1)

    // Without a call, recording and playback transition and deactivate normally.
    try await controller.configureForRecording(owner: .recording)
    #expect(await controller.mode == .recording)
    await controller.deactivate(owner: .recording)
    #expect(await controller.mode == .inactive)
    #expect(await controller.deactivateCount == 2)
}

@Test func birdPetStateEndsCleanlyOnSystemDragCancellation() {
    var state = BirdPetState()
    #expect(!state.active)
    #expect(state.end() == nil)

    #expect(state.dragChanged(speed: 0.4) == .petBegan)
    #expect(state.active)
    #expect(state.dragChanged(speed: 0.6) == .pet(speed: 0.6))

    // Simulated system drag cancellation (e.g. GestureState reset / scene background / disappear).
    #expect(state.end() == .petEnded)
    #expect(!state.active)
    // Subsequent end() calls are idempotent and do not emit duplicate .petEnded cues.
    #expect(state.end() == nil)
}

@Test func whisperTranscriberUsesAutoDetectLanguageForMultilingualSpeech() async throws {
    let tmpDir = FileManager.default.temporaryDirectory.appendingPathComponent("whisper-lang-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: tmpDir) }

    let runtime = FakeWhisperRuntime(reply: "สวัสดีครับ")
    let wkt = WhisperKitTranscriber(
        runtime: runtime, modelFolder: tmpDir, fallback: FakeAppleTranscriber(reply: "fallback"))
    let pcm = [Float](repeating: 0.1, count: 3_200)
    let out = try await wkt.transcribe(samples16k: pcm, locale: Locale(identifier: "en_US"), hints: ["Kestrel"])
    #expect(out == "สวัสดีครับ:Kestrel")
    // Must pass nil (auto-detect), never force "en" from the phone's device locale.
    #expect(runtime.capturedLanguages == [nil])
}

@MainActor @Test func catalogLoadFailureResetsTurnPauseToDefault() async throws {
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    var custom = try await FixtureService().speechCatalog()
    custom.pauseMs = 300
    service.customCatalog = custom
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()
    #expect(call.snapshot.waitMs == turnsWaitMs(turns: defaultTurns(pauseMs: 300)))
    await call.end()

    // Second call fails to fetch catalog -> must reset to default pause wait, not reuse 300 ms.
    service.failCatalog = true
    await chat.startCall()
    #expect(call.snapshot.waitMs == turnsWaitMs(turns: defaultTurns(pauseMs: nil)))
    await call.end()
}

@MainActor @Test func replyDuringBriefBackgroundNoisePlaysAfterEmptyTakeButDropsIfUserSpoke() async throws {
    let fakeAudio = FakeCallAudio()
    fakeAudio.takeError = TranscribeError.emptyAudio
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()

    // Brief background noise opens mic, reply arrives, noise stops with empty audio -> reply plays.
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    chat.apply(.item(item: Fixtures.item(301, .agent(text: "Here is your update."))))
    #expect(fakeAudio.spokenLines.isEmpty)

    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.spokenLines.count == 1 }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Here is your update."])

    // When the user actually speaks while a reply arrives, send user speech and do NOT speak the old reply.
    fakeAudio.takeError = nil
    fakeAudio.nextTranscript = "Actually hold on"
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    chat.apply(.item(item: Fixtures.item(302, .agent(text: "Old superseded answer."))))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken == ["Actually hold on"] && !call.transcribing }
    for _ in 0..<10 { await Task.yield() }
    #expect(service.spoken == ["Actually hold on"])
    #expect(fakeAudio.spokenLines.map(\.text) == ["Here is your update."])

    await call.end()
}

@Test func onDeviceSpeechRecognitionFailsClosedWhenUnavailable() async throws {
    let transcriber = AppleSpeechTranscriber(
        requestAuth: { true },
        recognizerProvider: { _ in nil }
    )
    do {
        _ = try await transcriber.transcribe(
            samples16k: [Float](repeating: 0.1, count: 3_200), locale: Locale(identifier: "en_US"))
        Issue.record("expected TranscribeError.recognizerUnavailable")
    } catch TranscribeError.recognizerUnavailable {}

    let session = AudioSessionController()
    let dictation = LiveDictationService(
        session: session,
        requestMicPermission: { true },
        requestAuth: { true },
        recognizerProvider: { _ in nil }
    )
    do {
        try await dictation.start(locale: Locale(identifier: "en_US"), hints: [], onSignal: { _ in })
        Issue.record("expected TranscribeError.recognizerUnavailable")
    } catch TranscribeError.recognizerUnavailable {
        #expect(await session.mode == .inactive)
    }
}

@MainActor @Test func whisperKitIsWiredByDefaultAndStoreDownloadsAndPersistsInRust() async throws {
    // Production default runtime must be LiveWhisperKitRuntime (not nil).
    #expect(WhisperKitTranscriber.defaultRuntime() is LiveWhisperKitRuntime)

    let tmpRoot = FileManager.default.temporaryDirectory.appendingPathComponent("cooee-whisper-dl-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: tmpRoot) }

    let catalog = try await FixtureService().speechCatalog()
    let variant = try #require(catalog.models.first)
    let downloadGate = AsyncStream.makeStream(of: Void.self)
    let downloadStarted = TestFlag()
    let downloadCount = LockedInt()
    let store = SpeechModelStore(
        root: tmpRoot,
        customDownloader: { picked, report in
            downloadCount.increment()
            downloadStarted.mark()
            report(0.4)
            for await _ in downloadGate.stream { break }
            report(1.0)
            let dir = tmpRoot.appendingPathComponent("models/\(picked.repo)/\(picked.name)", isDirectory: true)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            return dir
        }
    )

    // Starting a call with an unfetched model launches a background download and switches turns to Whisper once ready.
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, store: store, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    service.customCatalog = catalog
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()
    await waitUntil { downloadStarted.isSet }
    #expect(call.active)
    // A concurrent download call for the same variant deduplicates onto the in-flight task.
    let duplicate = Task { try await store.download(variant: variant) }
    downloadGate.continuation.yield(())
    downloadGate.continuation.finish()
    _ = try await duplicate.value
    #expect(downloadCount.value == 1)

    await waitUntil { call.readyModelFolder != nil }
    #expect(call.readyModelFolder != nil)

    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { !fakeAudio.takeCalls.isEmpty }
    #expect(fakeAudio.takeCalls[0].useWhisper)
    #expect(fakeAudio.takeCalls[0].hasFolder)

    // A fresh SpeechModelStore at the same root reads the persisted pick and fetched marker from Rust.
    let reloaded = SpeechModelStore(root: tmpRoot)
    #expect(await reloaded.readyFolder(for: variant) != nil)
    #expect(await reloaded.currentPick().kept?.name == variant.name)
    await reloaded.setPick(SpeechPick(name: variant.name, kept: variant))
    let reloadedAgain = SpeechModelStore(root: tmpRoot)
    #expect(await reloadedAgain.currentPick().name == variant.name)

    await call.end()
}

@MainActor @Test func slideToCancelLatchesUntilDragEndsAndDoesNotRestartOrSend() async throws {
    let fakeRecorder = FakeVoiceNoteService()
    let noteModel = VoiceNoteModel(service: fakeRecorder)
    var sentCount = 0

    // Press starts recording once.
    noteModel.handleHoldDragChanged(.zero)
    await waitUntil { fakeRecorder.recording }
    #expect(noteModel.phase == .holding)
    #expect(fakeRecorder.startCount == 1)

    // Slide left cancels recording.
    noteModel.handleHoldDragChanged(CGSize(width: -115, height: 0))
    #expect(noteModel.phase == .idle)
    await waitUntil { fakeRecorder.cancelled == 1 }

    // Further drag movements during the same finger-down gesture must NOT restart recording.
    noteModel.handleHoldDragChanged(CGSize(width: -120, height: 2))
    noteModel.handleHoldDragChanged(CGSize(width: -40, height: 0))
    for _ in 0..<10 { await Task.yield() }
    #expect(noteModel.phase == .idle)
    #expect(fakeRecorder.startCount == 1)
    #expect(!fakeRecorder.recording)

    // Releasing the cancelled drag must NOT send anything.
    noteModel.handleHoldDragEnded { _, _ in sentCount += 1 }
    for _ in 0..<10 { await Task.yield() }
    #expect(sentCount == 0)

    // A fresh drag after release starts recording normally, and system cancellation unlatches cleanly.
    noteModel.handleHoldDragChanged(.zero)
    await waitUntil { fakeRecorder.startCount == 2 && fakeRecorder.recording }
    #expect(noteModel.phase == .holding)
    noteModel.handleHoldDragCancelled()
    #expect(noteModel.phase == .idle)
    await waitUntil { fakeRecorder.cancelled == 2 }
}

@MainActor @Test func sendDictationPreservesFilesAttachedWhileDeliveryIsInFlight() async throws {
    let service = FakeService()
    let sendGate = AsyncStream.makeStream(of: Void.self)
    let sendEntered = TestFlag()
    service.pauseSend = {
        sendEntered.mark()
        for await _ in sendGate.stream { break }
    }
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service)
    let before = CooeeFFI.Attachment(name: "before.txt", data: Data("old".utf8))
    let during = CooeeFFI.Attachment(name: "during.txt", data: Data("new".utf8))
    chat.attached = [before]

    let sending = Task { await chat.sendDictation("Dictated note") }
    await waitUntil { sendEntered.isSet }
    // Original attachments were already cleared before awaiting network delivery; new attachments stay safe.
    #expect(chat.attached.isEmpty)
    chat.attached = [during]

    sendGate.continuation.yield(())
    sendGate.continuation.finish()
    await sending.value

    #expect(service.sentRecords.count == 1)
    #expect(service.sentRecords[0].text == "Dictated note")
    #expect(service.sentRecords[0].files == [before])
    #expect(chat.attached == [during])
}

@Test func rustKokoroRuntimeRejectsRemoteHostsViaRustClient() throws {
    do {
        _ = try RustKokoroRuntime(endpoint: try #require(URL(string: "https://example.com/v1/audio/speech")))
        Issue.record("expected Rust KokoroClient to reject non-loopback host")
    } catch {}

    let local = try RustKokoroRuntime(endpoint: try #require(URL(string: "http://127.0.0.1:8880/v1/audio/speech")))
    _ = local
}

@MainActor @Test func callAndDictationStartupFailuresSurfaceInChatActiveProblem() async throws {
    let fakeAudio = FakeCallAudio()
    fakeAudio.startError = TranscribeError.failed("Microphone access denied")
    let fakeDict = FakeDictationService()
    fakeDict.startError = TranscribeError.recognizerUnavailable
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let dictation = DictationModel(service: fakeDict)
    let service = FakeService()
    let chat = ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call, dictation: dictation)

    // Call startup failure leaves call inactive and surfaces error via chat.activeProblem.
    await chat.startCall()
    #expect(!call.active)
    #expect(call.error == "Microphone access denied")
    #expect(chat.activeProblem == "Microphone access denied")

    // Dictation startup failure clears stale call error and surfaces dictation error via chat.activeProblem.
    await chat.startDictation()
    #expect(!dictation.active)
    #expect(call.error == nil)
    #expect(dictation.error == TranscribeError.recognizerUnavailable.localizedDescription)
    #expect(chat.activeProblem == TranscribeError.recognizerUnavailable.localizedDescription)

    // Recovering dictation clears the error banner.
    fakeDict.startError = nil
    await chat.startDictation()
    #expect(dictation.active)
    #expect(chat.activeProblem == nil)
    await dictation.stop()
}

@Test func liveAudioServicesRequireMicrophonePermissionBeforeActivatingSession() async throws {
    let micDeniedCount = LockedInt()
    let speechAuthCalled = TestFlag()

    // 1. LiveCallAudioEngine denies start without activating audio session.
    let callSession = AudioSessionController()
    let callEngine = LiveCallAudioEngine(
        session: callSession,
        detector: ConstantDetector(prob: 0),
        synthesizer: FakeSystemSynth(),
        whisperRuntime: nil,
        appleFallback: FakeAppleTranscriber(reply: ""),
        requestMicPermission: {
            micDeniedCount.increment()
            return false
        }
    )
    do {
        _ = try await callEngine.start(turns: defaultTurns(pauseMs: nil), speaker: true)
        Issue.record("expected TranscribeError.microphoneUnauthorized for call")
    } catch TranscribeError.microphoneUnauthorized {
        #expect(await callSession.mode == .inactive)
    }

    // 2. LiveDictationService checks mic permission BEFORE requesting speech authorization or audio session.
    let dictSession = AudioSessionController()
    let dictService = LiveDictationService(
        session: dictSession,
        requestMicPermission: {
            micDeniedCount.increment()
            return false
        },
        requestAuth: {
            speechAuthCalled.mark()
            return true
        },
        recognizerProvider: { _ in nil }
    )
    do {
        try await dictService.start(locale: Locale(identifier: "en_US"), hints: [], onSignal: { _ in })
        Issue.record("expected TranscribeError.microphoneUnauthorized for dictation")
    } catch TranscribeError.microphoneUnauthorized {
        #expect(!speechAuthCalled.isSet)
        #expect(await dictSession.mode == .inactive)
    }

    // 3. LiveVoiceNoteRecorder denies startRecording without activating audio session.
    let noteSession = AudioSessionController()
    let noteRecorder = LiveVoiceNoteRecorder(
        session: noteSession,
        transcriber: FakeAppleTranscriber(reply: ""),
        requestMicPermission: {
            micDeniedCount.increment()
            return false
        }
    )
    do {
        try await noteRecorder.startRecording(onLevel: { _ in })
        Issue.record("expected TranscribeError.microphoneUnauthorized for voice note")
    } catch TranscribeError.microphoneUnauthorized {
        #expect(await noteSession.mode == .inactive)
    }

    #expect(micDeniedCount.value == 3)
}

@MainActor @Test func microphoneDenialAndRecoveryAcrossCallDictationAndVoiceNote() async throws {
    let micError = TranscribeError.microphoneUnauthorized
    let fakeAudio = FakeCallAudio()
    fakeAudio.startError = micError
    let fakeDict = FakeDictationService()
    fakeDict.startError = micError
    let fakeNote = PermissionGatedVoiceNoteService(allowMic: false)

    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let dictation = DictationModel(service: fakeDict)
    let voiceNote = VoiceNoteModel(service: fakeNote)
    let chat = ChatModel(
        id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst,
        service: FakeService(), call: call, voiceNote: voiceNote, dictation: dictation)

    // Denial surfaces clear Settings guidance and leaves all capture models inactive.
    await chat.startCall()
    #expect(!call.active)
    #expect(chat.activeProblem == micError.localizedDescription)

    await chat.startDictation()
    #expect(!dictation.active)
    #expect(chat.activeProblem == micError.localizedDescription)

    dictation.error = nil
    await voiceNote.beginHold()
    #expect(voiceNote.phase == .idle)
    #expect(chat.activeProblem == micError.localizedDescription)

    // Granting permission allows immediate recovery on all three surfaces and clears errors.
    fakeAudio.startError = nil
    await chat.startCall()
    #expect(call.active)
    #expect(chat.activeProblem == nil)
    await call.end()

    fakeDict.startError = nil
    await chat.startDictation()
    #expect(dictation.active)
    #expect(chat.activeProblem == nil)
    await dictation.stop()

    fakeNote.setMicAllowed(true)
    await voiceNote.beginHold()
    #expect(voiceNote.phase == .holding)
    #expect(voiceNote.error == nil)
    await voiceNote.cancel()
}

@MainActor @Test func dictationRestartRaceGuardsSupersededTeardownAndDelayedCallbacks() async throws {
    let raceService = RacingDictationService()
    let dictation = DictationModel(service: raceService)

    // Start session 1; its service.start suspends on gate 1.
    let firstStart = Task { await dictation.start(hints: ["First"]) }
    await waitUntil { raceService.startedCount == 1 }
    #expect(dictation.active)

    // Cancel session 1 and immediately start session 2 before session 1's startup finishes.
    await dictation.stop()
    #expect(!dictation.active)
    let stopsAfterFirstStop = raceService.stopCount
    #expect(stopsAfterFirstStop == 1)

    let secondStart = Task { await dictation.start(hints: ["Second"]) }
    await waitUntil { raceService.startedCount == 2 }
    raceService.releaseStart(index: 1)
    await secondStart.value
    #expect(dictation.active)

    // Now release superseded session 1's startup: it must NOT stop session 2!
    raceService.releaseStart(index: 0)
    await firstStart.value
    #expect(dictation.active)
    #expect(raceService.stopCount == stopsAfterFirstStop)

    // Delayed callbacks from session 1 must NOT overwrite session 2's transcript, level, or error.
    raceService.emit(index: 0, .heard(settled: "stale words", pending: "old"))
    raceService.emit(index: 0, .rms(0.95))
    raceService.emit(index: 0, .error("stale error"))
    for _ in 0..<10 { await Task.yield() }
    #expect(dictation.text.isEmpty)
    #expect(dictation.level == 0)
    #expect(dictation.error == nil)

    // Callbacks from session 2 update state normally.
    raceService.emit(index: 1, .heard(settled: "fresh words", pending: ""))
    await waitUntil { dictation.text == "fresh words" }
    #expect(dictation.text == "fresh words")
    #expect(dictation.error == nil)

    await dictation.stop()
}

@Test func offlineWhisperKitRejectsMissingOrInvalidTokenizerWithoutNetworkingAndLoadsValidLocalTokenizer() async throws {
    let tmpRoot = FileManager.default.temporaryDirectory
        .appendingPathComponent("cooee-offline-tok-\(UUID().uuidString)", isDirectory: true)
    defer { try? FileManager.default.removeItem(at: tmpRoot) }

    let modelDir = tmpRoot.appendingPathComponent(
        "models/argmaxinc/whisperkit-coreml/openai_whisper-large-v3", isDirectory: true)
    let tokRoot = tmpRoot.appendingPathComponent("tokenizers", isDirectory: true)
    try FileManager.default.createDirectory(at: modelDir, withIntermediateDirectories: true)
    try FileManager.default.createDirectory(at: tokRoot, withIntermediateDirectories: true)

    let runtime = LiveWhisperKitRuntime(tokenizerFolder: tokRoot)

    // Missing tokenizer must fail locally without attempting any Hub download.
    do {
        _ = try await runtime.transcribe(
            samples16k: [Float](repeating: 0.1, count: 3_200),
            modelFolder: modelDir,
            language: nil,
            hints: []
        )
        Issue.record("expected offline tokenizer error when tokenizer files are missing")
    } catch TranscribeError.failed(let reason) {
        #expect(reason.localizedCaseInsensitiveContains("tokenizer"))
    }

    // Present tokenizer.json without tokenizer_config.json must fail offline.
    let repoDir = tokRoot.appendingPathComponent("models/openai/whisper-large-v3", isDirectory: true)
    try FileManager.default.createDirectory(at: repoDir, withIntermediateDirectories: true)
    try Data("{}".utf8).write(to: repoDir.appendingPathComponent("tokenizer.json"))
    do {
        _ = try await runtime.validateOfflineTokenizer(repo: "openai/whisper-large-v3", modelFolder: modelDir)
        Issue.record("expected offline validation failure when tokenizer_config.json is missing")
    } catch TranscribeError.failed(let reason) {
        #expect(reason.localizedCaseInsensitiveContains("config"))
    }

    // Malformed tokenizer.json (missing model/vocab/merges) must fail cleanly instead of crashing or fetching.
    let validConfig = """
    {
      "tokenizer_class": "WhisperTokenizer",
      "unk_token": "<|endoftext|>",
      "bos_token": "<|endoftext|>",
      "eos_token": "<|endoftext|>"
    }
    """
    try Data(validConfig.utf8).write(to: repoDir.appendingPathComponent("tokenizer_config.json"))
    do {
        _ = try await runtime.validateOfflineTokenizer(repo: "openai/whisper-large-v3", modelFolder: modelDir)
        Issue.record("expected offline validation failure for malformed tokenizer.json")
    } catch TranscribeError.failed(let reason) {
        #expect(reason.localizedCaseInsensitiveContains("invalid"))
    }

    // Write minimal valid BPE WhisperTokenizer tokenizer.json matching Rust-provisioned layout.
    let validTokenizer = """
    {
      "version": "1.0",
      "truncation": null,
      "padding": null,
      "added_tokens": [],
      "normalizer": null,
      "pre_tokenizer": {"type": "ByteLevel", "add_prefix_space": false, "trim_offsets": true, "use_regex": true},
      "post_processor": null,
      "decoder": {"type": "ByteLevel", "add_prefix_space": true, "trim_offsets": true, "use_regex": true},
      "model": {
        "type": "BPE",
        "vocab": {"<|endoftext|>": 0, "h": 1, "e": 2, "he": 3},
        "merges": ["h e"]
      }
    }
    """
    try Data(validTokenizer.utf8).write(to: repoDir.appendingPathComponent("tokenizer.json"))

    // Validation succeeds offline even when LiveWhisperKitRuntime is initialized with a different default tokenizerFolder
    // because sibling <storeRoot>/tokenizers/models/<repo> is resolved locally.
    let resolved = try await runtime.validateOfflineTokenizer(repo: "openai/whisper-large-v3", modelFolder: modelDir)
    #expect(resolved.standardizedFileURL == repoDir.standardizedFileURL)
    let defaultRuntime = LiveWhisperKitRuntime(tokenizerFolder: tmpRoot.appendingPathComponent("other-tok", isDirectory: true))
    let siblingResolved = try await defaultRuntime.validateOfflineTokenizer(
        repo: "openai/whisper-large-v3", modelFolder: modelDir)
    #expect(siblingResolved.standardizedFileURL == repoDir.standardizedFileURL)
}

private final class PermissionGatedVoiceNoteService: VoiceNoteService, @unchecked Sendable {
    private let lock = NSLock()
    private var allowed: Bool
    var recording = false

    init(allowMic: Bool) { self.allowed = allowMic }
    func setMicAllowed(_ next: Bool) { lock.withLock { allowed = next } }

    func startRecording(onLevel: @escaping @Sendable (Float) -> Void) async throws {
        guard lock.withLock({ allowed }) else { throw TranscribeError.microphoneUnauthorized }
        lock.withLock { recording = true }
        onLevel(0.4)
    }

    func stopRecording() async throws -> VoiceNoteAudio {
        lock.withLock { recording = false }
        return VoiceNoteAudio(data: Data("m4a".utf8), seconds: 2)
    }

    func cancelRecording() async { lock.withLock { recording = false } }
    func transcribe(m4aData: Data, locale: Locale) async throws -> String { "" }
    func play(data: Data, onProgress: @escaping @Sendable (Double, Bool) -> Void) async throws {}
    func stopPlayback() async {}
}

private final class RacingDictationService: DictationService, @unchecked Sendable {
    private let lock = NSLock()
    private var handlers: [@Sendable (DictationSignal) -> Void] = []
    private var gates: [CheckedContinuation<Void, Never>?] = []
    private var preReleased: Set<Int> = []
    private var starts = 0
    private var stops = 0

    var startedCount: Int { lock.withLock { starts } }
    var stopCount: Int { lock.withLock { stops } }

    func start(
        locale: Locale, hints: [String], onSignal: @escaping @Sendable (DictationSignal) -> Void
    ) async throws {
        let idx: Int = lock.withLock {
            let current = starts
            starts += 1
            handlers.append(onSignal)
            gates.append(nil)
            return current
        }
        let alreadyReleased: Bool = lock.withLock { preReleased.remove(idx) != nil }
        if !alreadyReleased {
            await withCheckedContinuation { cont in
                let shouldResumeNow: Bool = lock.withLock {
                    if preReleased.remove(idx) != nil { return true }
                    gates[idx] = cont
                    return false
                }
                if shouldResumeNow { cont.resume() }
            }
        }
    }

    func releaseStart(index: Int) {
        let cont: CheckedContinuation<Void, Never>? = lock.withLock {
            if index < gates.count, let c = gates[index] {
                gates[index] = nil
                return c
            }
            preReleased.insert(index)
            return nil
        }
        cont?.resume()
    }

    func emit(index: Int, _ signal: DictationSignal) {
        let handler: (@Sendable (DictationSignal) -> Void)? = lock.withLock {
            index < handlers.count ? handlers[index] : nil
        }
        handler?(signal)
    }

    func stop() async {
        lock.withLock { stops += 1 }
    }
}

private final class LockedInt: @unchecked Sendable {
    private let lock = NSLock()
    private var count = 0
    func increment() { lock.withLock { count += 1 } }
    var value: Int { lock.withLock { count } }
}

private final class RecordingTranscriber: SpeechTranscriber, @unchecked Sendable {
    private let lock = NSLock()
    private var chunks: [(count: Int, marker: Float)] = []

    var recorded: [(count: Int, marker: Float)] { lock.withLock { chunks } }

    func transcribe(samples16k: [Float], locale: Locale, hints: [String]) async throws -> String {
        let marker = samples16k.first ?? 0
        let idx: Int = lock.withLock {
            let n = chunks.count + 1
            chunks.append((samples16k.count, marker))
            return n
        }
        return "seg\(idx)"
    }
}

@Test func inputFormatValidationRejectsInvalidHardwareWithoutCrashingCallOrDictation() async throws {
    let valid = try #require(AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 1))
    #expect(try AudioResampler.validateInputFormat(valid).sampleRate == 48_000)

    var zeroDesc = AudioStreamBasicDescription()
    zeroDesc.mSampleRate = 0
    zeroDesc.mFormatID = kAudioFormatLinearPCM
    zeroDesc.mChannelsPerFrame = 0
    if let invalid = AVAudioFormat(streamDescription: &zeroDesc) {
        do {
            _ = try AudioResampler.validateInputFormat(invalid)
            Issue.record("expected TranscribeError.microphoneUnavailable for 0 Hz / 0 ch format")
        } catch TranscribeError.microphoneUnavailable {}
    }

    // LiveCallAudioEngine rejects invalid input format cleanly without crashing and deactivates the session.
    let callSession = AudioSessionController()
    let callEngine = LiveCallAudioEngine(
        session: callSession,
        detector: ConstantDetector(prob: 0),
        synthesizer: FakeSystemSynth(),
        whisperRuntime: nil,
        appleFallback: FakeAppleTranscriber(reply: ""),
        requestMicPermission: { true },
        validateInputFormat: { _ in throw TranscribeError.microphoneUnavailable }
    )
    do {
        _ = try await callEngine.start(turns: defaultTurns(pauseMs: nil), speaker: true)
        Issue.record("expected TranscribeError.microphoneUnavailable from LiveCallAudioEngine.start")
    } catch TranscribeError.microphoneUnavailable {
        #expect(await callSession.mode == .inactive)
        #expect(await callSession.deactivateCount == 1)
    }

    // LiveDictationService rejects invalid input format cleanly without crashing and deactivates the session.
    let dictSession = AudioSessionController()
    let dictService = LiveDictationService(
        session: dictSession,
        requestMicPermission: { true },
        requestAuth: { true },
        recognizerProvider: { _ in nil },
        validateInputFormat: { _ in throw TranscribeError.microphoneUnavailable }
    )
    do {
        try await dictService.startEngineForTesting(onSignal: { _ in })
        Issue.record("expected TranscribeError.microphoneUnavailable from LiveDictationService")
    } catch TranscribeError.microphoneUnavailable {
        #expect(await dictSession.mode == .inactive)
        #expect(await dictSession.deactivateCount == 1)
    }
}

@MainActor @Test func speakerToggleClearsDefaultToSpeakerWhenSwitchingToReceiver() async throws {
    let controller = AudioSessionController()
    try await controller.configureForCall(speaker: true)
    #expect(await controller.mode == .call(speaker: true))
    #expect(await controller.appliedCallConfig == CallAudioConfig(defaultToSpeaker: true, overrideSpeaker: true))
    #expect(await controller.currentRoute() == .speaker)

    // Switching back to receiver must clear defaultToSpeaker so .none does not restore loudspeaker.
    try await controller.setSpeaker(false)
    #expect(await controller.mode == .call(speaker: false))
    #expect(await controller.appliedCallConfig == CallAudioConfig(defaultToSpeaker: false, overrideSpeaker: false))
    #expect(await controller.currentRoute() == .earpiece)

    try await controller.setSpeaker(true)
    #expect(await controller.appliedCallConfig == CallAudioConfig(defaultToSpeaker: true, overrideSpeaker: true))

    await controller.deactivate(owner: .call)
    #expect(await controller.mode == .inactive)
    #expect(await controller.appliedCallConfig == nil)

    // CallModel.toggleSpeaker preserves state and surfaces an error if switching audio routes fails.
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    await call.toggleSpeaker()
    #expect(!call.speaker)
    #expect(!fakeAudio.speaker)
    fakeAudio.speakerError = TranscribeError.failed("Audio route unavailable")
    await call.toggleSpeaker()
    #expect(!call.speaker)
    #expect(call.error == "Audio route unavailable")
}

@MainActor @Test func longUtteranceSplitsIntoOrderedSegmentsWithoutLosingSpeech() async throws {
    // 1. LiveCallAudioEngine splits long speech into ordered segments and preserves every sample.
    let recorder = RecordingTranscriber()
    let engine = LiveCallAudioEngine(
        session: AudioSessionController(),
        detector: ConstantDetector(prob: 0.95),
        synthesizer: FakeSystemSynth(),
        whisperRuntime: nil,
        appleFallback: recorder,
        maxSegmentSamples: 2_048 // 4 frames of 512 samples
    )
    let turns = defaultTurns(pauseMs: nil)
    let signals = await engine.beginTestSession(turns: turns)
    let readyCount = LockedInt()
    let signalTask = Task {
        for await sig in signals {
            if sig == .segmentReady { readyCount.increment() }
        }
    }

    // Open VAD gate (5 frames * 32 ms = 160 ms onset -> capturing begins on frame 5),
    // then feed 3 tagged chunks totaling 5,632 captured samples (2 full 2,048-sample segments + 1,536 tail -> add 1 more frame = 2,048).
    let warmup = [Float](repeating: 0.1, count: 512 * 4) // pre-roll (2,048 samples)
    let chunk1 = [Float](repeating: 0.2, count: 512 * 4) // triggers onset on 1st frame + fills seg2
    let chunk2 = [Float](repeating: 0.3, count: 512 * 4) // fills seg3
    await engine.ingestForTesting(warmup)
    await engine.ingestForTesting(chunk1)
    await engine.ingestForTesting(chunk2)
    await waitUntil { readyCount.value >= 2 }
    #expect(await engine.queuedSegmentCount() == 3)

    // Streaming takeSegment drains segments in FIFO order, and final take transcribes any remainder.
    let first = try await engine.takeSegment(useWhisper: false, modelFolder: nil, locale: Locale(identifier: "en_US"))
    let rest = try await engine.take(useWhisper: false, modelFolder: nil, locale: Locale(identifier: "en_US"))
    #expect(first == "seg1")
    #expect(rest == "seg2 seg3")
    #expect(recorder.recorded.map(\.count) == [2_048, 2_048, 2_048])
    #expect(recorder.recorded.map(\.marker) == [0.1, 0.2, 0.3])
    signalTask.cancel()
    await engine.stop()

    // 2. CallModel transcribes segments in strict FIFO order and combines them with the final utterance.
    let fakeAudio = FakeCallAudio()
    let segmentTexts = ["First minute", "Second minute"]
    fakeAudio.onTakeSegment = { idx in segmentTexts[idx] }
    fakeAudio.nextTranscript = "final words"
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    fakeAudio.emit(.segmentReady)
    fakeAudio.emit(.segmentReady)
    await waitUntil { fakeAudio.segmentTakeCalls == 2 }
    // Segments must NOT prematurely send partial replies while the caller is still speaking.
    #expect(service.spoken.isEmpty)

    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken.count == 1 }
    #expect(service.spoken == ["First minute Second minute final words"])

    // If the trailing tail after a rollover segment is empty, the prior segments are still delivered.
    fakeAudio.onTakeSegment = { _ in "Only prior segment" }
    fakeAudio.takeError = TranscribeError.emptyAudio
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    fakeAudio.emit(.segmentReady)
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken.count == 2 }
    #expect(service.spoken[1] == "Only prior segment")

    await call.end()
}

@MainActor @Test func dictationCleansUpEngineAndSessionOnRecognitionFailureAndFinalResult() async throws {
    // 1. LiveDictationService releases the audio session on both recognition failure and final recognition.
    let session = AudioSessionController()
    let live = LiveDictationService(session: session)
    let recordedSignals = LockedSignals()

    let token1 = try await live.beginTestSession()
    #expect(await session.mode == .recording)
    await live.handleRecognitionUpdate(
        token: token1, text: nil, isFinal: false, errorMessage: "Speech engine failed"
    ) { recordedSignals.append($0) }
    #expect(await session.mode == .inactive)
    #expect(await session.deactivateCount == 1)
    #expect(recordedSignals.values == [.error("Speech engine failed")])
    // Stale callback for token1 after cleanup is ignored.
    await live.handleRecognitionUpdate(
        token: token1, text: "late", isFinal: true, errorMessage: nil
    ) { recordedSignals.append($0) }
    #expect(recordedSignals.values == [.error("Speech engine failed")])

    let token2 = try await live.beginTestSession()
    #expect(await session.mode == .recording)
    await live.handleRecognitionUpdate(
        token: token2, text: "Final phrase", isFinal: true, errorMessage: nil
    ) { recordedSignals.append($0) }
    #expect(await session.mode == .inactive)
    #expect(await session.deactivateCount == 2)
    #expect(recordedSignals.values.suffix(2) == [.heard(settled: "Final phrase", pending: ""), .finished])

    // 2. DictationModel stops the service and deactivates on error; stops recording on final result while preserving text to send.
    let fakeDict = FakeDictationService()
    let dictation = DictationModel(service: fakeDict)
    var delivered: [String] = []

    await dictation.start()
    #expect(dictation.active)
    fakeDict.handler?(.rms(0.5))
    await waitUntil { dictation.level > 0 }
    fakeDict.handler?(.error("Audio interrupted"))
    await waitUntil { !dictation.active && fakeDict.stoppedCount == 1 }
    #expect(dictation.error == "Audio interrupted")
    #expect(dictation.level == 0)

    await dictation.start()
    fakeDict.handler?(.rms(0.6))
    fakeDict.handler?(.heard(settled: "Ready to send", pending: ""))
    fakeDict.handler?(.finished)
    await waitUntil { fakeDict.stoppedCount == 2 && dictation.level == 0 }
    #expect(dictation.active)
    #expect(dictation.text == "Ready to send")
    // Delayed RMS after terminal .finished is ignored.
    fakeDict.handler?(.rms(0.9))
    for _ in 0..<5 { await Task.yield() }
    #expect(dictation.level == 0)
    await dictation.send { delivered.append($0) }
    #expect(!dictation.active)
    #expect(delivered == ["Ready to send"])

    // Empty final result closes dictation cleanly as well as stopping the service.
    await dictation.start()
    fakeDict.handler?(.finished)
    await waitUntil { !dictation.active && fakeDict.stoppedCount == 4 }
}

@MainActor @Test func defaultCallAndVoiceNoteModelsShareSpeechModelStoreAcrossChats() async throws {
    let callA = CallModel(audio: FakeCallAudio())
    let callB = CallModel(audio: FakeCallAudio())
    #expect(callA.store === SpeechModelStore.shared)
    #expect(callA.store === callB.store)

    // A coalesced caller joining an in-flight download receives the latest progress immediately.
    let tmpRoot = FileManager.default.temporaryDirectory
        .appendingPathComponent("cooee-shared-dl-\(UUID().uuidString)", isDirectory: true)
    defer { try? FileManager.default.removeItem(at: tmpRoot) }
    let catalog = try await FixtureService().speechCatalog()
    let variant = try #require(catalog.models.first)
    let gate = AsyncStream.makeStream(of: Void.self)
    let started = TestFlag()
    let runs = LockedInt()
    let store = SpeechModelStore(
        root: tmpRoot,
        customDownloader: { picked, report in
            runs.increment()
            report(0.45)
            started.mark()
            for await _ in gate.stream { break }
            report(1.0)
            let dir = tmpRoot.appendingPathComponent("models/\(picked.repo)/\(picked.name)", isDirectory: true)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            return dir
        }
    )

    let first = Task { try await store.download(variant: variant) }
    await waitUntil { started.isSet }
    let sawInitialProgress = TestFlag()
    let second = Task {
        try await store.download(variant: variant) { frac in
            if frac >= 0.4 { sawInitialProgress.mark() }
        }
    }
    await waitUntil { sawInitialProgress.isSet }
    gate.continuation.yield(())
    gate.continuation.finish()
    let (u1, u2) = try await (first.value, second.value)
    #expect(u1 == u2)
    #expect(runs.value == 1)
}

@MainActor @Test func streamingReplyPreservesSuppressedPrefixWhenNoiseEndsMidStream() async throws {
    let fakeAudio = FakeCallAudio()
    fakeAudio.takeError = TranscribeError.emptyAudio
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()

    // 1. Noise opens mic before first delta and ends mid-stream with empty audio: "Do not proceed." must NOT become "proceed."
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    chat.apply(.text(text: "Do not "))
    #expect(fakeAudio.spokenLines.isEmpty)

    fakeAudio.emit(.vad(.silence))
    await waitUntil { !call.snapshot.speaking && !call.transcribing && fakeAudio.takeCalls.count == 1 }
    chat.apply(.text(text: "proceed. "))
    chat.apply(.item(item: Fixtures.item(401, .agent(text: "Do not proceed."))))
    await waitUntil { fakeAudio.spokenLines.count == 1 }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Do not proceed."])

    // 2. Noise opens mic after an unspoken prefix delta, remaining sentence arrives during noise, noise ends empty -> full sentence plays.
    chat.apply(.text(text: "Do not "))
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    chat.apply(.text(text: "delete. "))
    #expect(fakeAudio.spokenLines.count == 1)
    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.spokenLines.count == 2 }
    chat.apply(.item(item: Fixtures.item(402, .agent(text: "Do not delete."))))
    for _ in 0..<5 { await Task.yield() }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Do not proceed.", "Do not delete."])

    // 3. Real user speech during streaming suppresses both buffered and remaining deltas.
    fakeAudio.takeError = nil
    fakeAudio.nextTranscript = "Wait stop"
    chat.apply(.text(text: "Never "))
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    chat.apply(.text(text: "mind. "))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { service.spoken == ["Wait stop"] && !call.transcribing }
    chat.apply(.text(text: "Extra tail. "))
    chat.apply(.item(item: Fixtures.item(403, .agent(text: "Never mind. Extra tail."))))
    for _ in 0..<5 { await Task.yield() }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Do not proceed.", "Do not delete."])

    // 4. Muting a noisy mic mid-stream preserves buffered deltas instead of truncating the reply.
    fakeAudio.takeError = TranscribeError.emptyAudio
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking }
    chat.apply(.text(text: "Do not "))
    await call.toggleMute()
    chat.apply(.text(text: "cancel. "))
    chat.apply(.item(item: Fixtures.item(404, .agent(text: "Do not cancel."))))
    await waitUntil { fakeAudio.spokenLines.count == 3 }
    #expect(fakeAudio.spokenLines.map(\.text) == ["Do not proceed.", "Do not delete.", "Do not cancel."])

    await call.end()
}

private actor ScriptedDetector: SpeechDetector {
    private var probabilities: [Float]
    private var index = 0

    init(probabilities: [Float]) { self.probabilities = probabilities }
    func reset() async { index = 0 }

    func score(frame16k: [Float]) async -> Float {
        guard index < probabilities.count else { return 0 }
        let p = probabilities[index]
        index += 1
        return p
    }
}

private final class SampleCapturingTranscriber: SpeechTranscriber, @unchecked Sendable {
    private let lock = NSLock()
    private var takes: [[Float]] = []

    var capturedTakes: [[Float]] { lock.withLock { takes } }

    func transcribe(samples16k: [Float], locale: Locale, hints: [String]) async throws -> String {
        let idx: Int = lock.withLock {
            takes.append(samples16k)
            return takes.count
        }
        return "turn\(idx)"
    }
}

@Test func preRollBufferIsClearedAfterConsumptionAndDoesNotLeakBetweenUtterances() async throws {
    // 10 silence frames (320ms pre-roll), 5 speech frames (onset), 4 silence frames (trail -> silence edge),
    // then for Turn 2: only 4 speech frames (128ms pre-roll) + 1 onset frame (less than 320ms preRollCapacity!),
    // then after mute/unmute: 4 silence frames (before mute) + 5 speech frames (after unmute).
    let probs: [Float] =
        Array(repeating: 0.1, count: 10)
        + Array(repeating: 0.95, count: 5)
        + Array(repeating: 0.1, count: 4)
        + Array(repeating: 0.95, count: 5)
        + Array(repeating: 0.1, count: 4)
        + Array(repeating: 0.1, count: 4)
        + Array(repeating: 0.95, count: 5)
    let detector = ScriptedDetector(probabilities: probs)
    let transcriber = SampleCapturingTranscriber()
    let engine = LiveCallAudioEngine(
        session: AudioSessionController(),
        detector: detector,
        synthesizer: FakeSystemSynth(),
        whisperRuntime: nil,
        appleFallback: transcriber
    )
    let turns = defaultTurns(pauseMs: nil)
    _ = await engine.beginTestSession(turns: turns)

    // Turn 1: pre-roll marked 0.11, speech marked 0.12, trailing silence marked 0.13.
    await engine.ingestForTesting([Float](repeating: 0.11, count: 512 * 10))
    await engine.ingestForTesting([Float](repeating: 0.12, count: 512 * 5))
    await engine.ingestForTesting([Float](repeating: 0.13, count: 512 * 4))
    let first = try await engine.take(useWhisper: false, modelFolder: nil, locale: Locale(identifier: "en_US"))
    #expect(first == "turn1")

    // Turn 2 starts immediately with only 5 frames (160ms < 320ms preRollCapacity) marked 0.22 + silence 0.23.
    await engine.ingestForTesting([Float](repeating: 0.22, count: 512 * 5))
    await engine.ingestForTesting([Float](repeating: 0.23, count: 512 * 4))
    let second = try await engine.take(useWhisper: false, modelFolder: nil, locale: Locale(identifier: "en_US"))
    #expect(second == "turn2")

    // Turn 3: pre-roll 0.31 accumulated before mute must not leak after unmute into 0.42 speech.
    await engine.ingestForTesting([Float](repeating: 0.31, count: 512 * 4))
    await engine.setMuted(true)
    await engine.setMuted(false)
    await engine.ingestForTesting([Float](repeating: 0.42, count: 512 * 5))
    let third = try await engine.take(useWhisper: false, modelFolder: nil, locale: Locale(identifier: "en_US"))
    #expect(third == "turn3")

    let takes = transcriber.capturedTakes
    try #require(takes.count == 3)
    #expect(takes[0].contains(0.11))
    #expect(takes[0].contains(0.12))
    #expect(!takes[1].contains(0.11))
    #expect(!takes[1].contains(0.12))
    #expect(!takes[1].contains(0.13))
    #expect(takes[1].allSatisfy { $0 == 0.22 || $0 == 0.23 })
    #expect(!takes[2].contains(0.31))
    #expect(takes[2].allSatisfy { $0 == 0.42 })

    await engine.stop()
}

@MainActor @Test func speechModelStoreKeysDownloadsAndStateByEffectiveRepoAndName() async throws {
    let tmpRoot = FileManager.default.temporaryDirectory
        .appendingPathComponent("cooee-repo-key-dl-\(UUID().uuidString)", isDirectory: true)
    defer { try? FileManager.default.removeItem(at: tmpRoot) }

    let variantA = SpeechVariant(
        name: "fast", repo: "orgA/whisper", label: "Fast A", megabytes: 100, note: nil)
    let variantB = SpeechVariant(
        name: "fast", repo: "orgB/whisper", label: "Fast B", megabytes: 100, note: nil)

    let gateA = AsyncStream.makeStream(of: Void.self)
    let startedA = TestFlag()
    let failA = TestFlag()
    let runs = LockedInt()
    let store = SpeechModelStore(
        root: tmpRoot,
        customDownloader: { picked, report in
            runs.increment()
            if picked.repo == "orgA/whisper" {
                report(0.35)
                startedA.mark()
                for await _ in gateA.stream { break }
                if failA.isSet {
                    throw TranscribeError.failed("orgA failed")
                }
            } else {
                report(0.75)
            }
            let dir = tmpRoot.appendingPathComponent("models/\(picked.repo)/\(picked.name)", isDirectory: true)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            return dir
        }
    )

    // Start orgA download and pause at 35%.
    let taskA = Task { try await store.download(variant: variantA) }
    await waitUntil { startedA.isSet }
    var stateA = await store.state(for: variantA)
    for _ in 0..<50 where stateA != .fetching(0.35) {
        await Task.yield()
        stateA = await store.state(for: variantA)
    }
    #expect(stateA == .fetching(0.35))
    // Identically named variant from orgB must NOT see orgA's fetching state.
    #expect(await store.state(for: variantB) == .notFetched)

    // Downloading orgB concurrently must run separately, report its own progress, and return orgB's folder.
    let sawBProgress = TestFlag()
    let sawAProgressLeak = TestFlag()
    let urlB = try await store.download(variant: variantB) { frac in
        if abs(frac - 0.35) < 0.01 { sawAProgressLeak.mark() }
        if frac >= 0.7 { sawBProgress.mark() }
    }
    #expect(urlB.path.hasSuffix("models/orgB/whisper/fast"))
    #expect(!sawAProgressLeak.isSet)
    await waitUntil { sawBProgress.isSet }
    #expect(sawBProgress.isSet)

    // Failing orgA must only mark orgA failed, not orgB.
    failA.mark()
    gateA.continuation.yield(())
    gateA.continuation.finish()
    do {
        _ = try await taskA.value
        Issue.record("expected orgA download failure")
    } catch {
        #expect(await store.state(for: variantA) == .failed("orgA failed"))
        #expect(await store.state(for: variantB) == .ready(await store.folder(for: variantB)))
    }
    #expect(runs.value == 2)
}

private final class LockedSignals: @unchecked Sendable {
    private let lock = NSLock()
    private var list: [DictationSignal] = []
    func append(_ signal: DictationSignal) { lock.withLock { list.append(signal) } }
    var values: [DictationSignal] { lock.withLock { list } }
}

private actor PausingResetDetector: SpeechDetector {
    private var armed = false
    private let entered: TestFlag
    private var waiter: CheckedContinuation<Void, Never>?

    init(entered: TestFlag) { self.entered = entered }

    func armNextReset() { armed = true }

    func releaseReset() {
        waiter?.resume()
        waiter = nil
    }

    func score(frame16k: [Float]) async -> Float { 0 }

    func reset() async {
        guard armed else { return }
        armed = false
        entered.mark()
        await withCheckedContinuation { cont in
            waiter = cont
        }
    }
}

@Test func callAudioEngineHangupDuringInterruptionRecoveryNeverRestartsGraph() async throws {
    let enteredReset = TestFlag()
    let graphAttempted = TestFlag()
    let detector = PausingResetDetector(entered: enteredReset)
    let session = AudioSessionController()
    let engine = LiveCallAudioEngine(
        session: session,
        detector: detector,
        synthesizer: FakeSystemSynth(),
        whisperRuntime: nil,
        appleFallback: SampleCapturingTranscriber(),
        requestMicPermission: { true },
        validateInputFormat: { _ in
            graphAttempted.mark()
            throw TranscribeError.microphoneUnavailable
        }
    )

    // 1. Hangup while resume() is suspended inside detector.reset() must never recreate the audio graph.
    _ = await engine.beginTestSession(turns: defaultTurns(pauseMs: nil))
    await detector.armNextReset()
    let resumeTask = Task { try await engine.resume() }
    await waitUntil { enteredReset.isSet }
    #expect(await session.mode == .call(speaker: true))

    await engine.stop()
    await detector.releaseReset()
    try await resumeTask.value

    #expect(!graphAttempted.isSet)
    #expect(!(await engine.hasActiveEngine()))
    #expect(await session.mode == .inactive)

    // 2. Hangup while start() is suspended inside detector.reset() must cancel cleanly without starting graph.
    let startResetEntered = TestFlag()
    let startGraphAttempted = TestFlag()
    let startDetector = PausingResetDetector(entered: startResetEntered)
    let startSession = AudioSessionController()
    let startEngine = LiveCallAudioEngine(
        session: startSession,
        detector: startDetector,
        synthesizer: FakeSystemSynth(),
        whisperRuntime: nil,
        appleFallback: SampleCapturingTranscriber(),
        requestMicPermission: { true },
        validateInputFormat: { _ in
            startGraphAttempted.mark()
            throw TranscribeError.microphoneUnavailable
        }
    )
    await startDetector.armNextReset()
    let startTask = Task { try await startEngine.start(turns: defaultTurns(pauseMs: nil), speaker: true) }
    await waitUntil { startResetEntered.isSet }

    await startEngine.stop()
    await startDetector.releaseReset()
    do {
        _ = try await startTask.value
        Issue.record("expected CancellationError when stopped during detector.reset()")
    } catch is CancellationError {}
    #expect(!startGraphAttempted.isSet)
    #expect(!(await startEngine.hasActiveEngine()))
    #expect(await startSession.mode == .inactive)
}

@MainActor @Test func microphoneCaptureIsMutuallyExclusiveAcrossStartupAndActiveStates() async throws {
    let fakeAudio = FakeCallAudio()
    let fakeDict = FakeDictationService()
    let fakeRecorder = FakeVoiceNoteService()
    let service = FakeService()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let dictation = DictationModel(service: fakeDict)
    let voiceNote = VoiceNoteModel(service: fakeRecorder)
    let chat = ChatModel(
        id: "t-exclusive", title: "Kestrel", persona: Fixtures.analyst,
        service: service, call: call, voiceNote: voiceNote, dictation: dictation)

    // 1. Dictation starting (suspended) & active blocks both call and voice note.
    let dictGate = AsyncStream.makeStream(of: Void.self)
    let dictEntered = TestFlag()
    fakeDict.pauseStart = {
        dictEntered.mark()
        for await _ in dictGate.stream { break }
    }
    let dictStartTask = Task { await chat.startDictation() }
    await waitUntil { dictEntered.isSet }
    #expect(dictation.active)

    await chat.startCall()
    await voiceNote.beginHold()
    voiceNote.handleHoldDragChanged(.zero)
    #expect(!call.active && !call.starting && fakeAudio.startCount == 0)
    #expect(voiceNote.phase == .idle && fakeRecorder.startCount == 0)

    dictGate.continuation.yield(())
    dictGate.continuation.finish()
    await dictStartTask.value
    await chat.startCall()
    #expect(!call.active && fakeAudio.startCount == 0)
    await dictation.stop()
    fakeDict.pauseStart = nil

    // 2. Holding & locked voice note blocks both call and dictation.
    await voiceNote.beginHold()
    await voiceNote.updateDrag(CGSize(width: 0, height: -80))
    #expect(voiceNote.phase == .locked)
    await chat.startCall()
    await chat.startDictation()
    #expect(!call.active && fakeAudio.startCount == 0)
    #expect(!dictation.active && fakeDict.startCount == 1)
    await voiceNote.cancel()

    // 3. Call starting (suspended in catalog load) blocks dictation and voice note; active call also blocks them.
    let callGate = AsyncStream.makeStream(of: Void.self)
    let callEntered = TestFlag()
    service.pauseCatalog = {
        callEntered.mark()
        for await _ in callGate.stream { break }
    }
    let callStartTask = Task { await chat.startCall() }
    await waitUntil { callEntered.isSet }
    #expect(call.starting && !call.active)

    await chat.startDictation()
    await voiceNote.beginHold()
    voiceNote.handleHoldDragChanged(.zero)
    #expect(!dictation.active && fakeDict.startCount == 1)
    #expect(voiceNote.phase == .idle && fakeRecorder.startCount == 1)

    callGate.continuation.yield(())
    callGate.continuation.finish()
    await callStartTask.value
    service.pauseCatalog = nil
    #expect(call.active && !call.starting)

    await chat.startDictation()
    await voiceNote.beginHold()
    #expect(!dictation.active && fakeDict.startCount == 1)
    #expect(voiceNote.phase == .idle && fakeRecorder.startCount == 1)

    await call.end()

    // Once call ends, composer dictation works normally again.
    await chat.startDictation()
    #expect(dictation.active && fakeDict.startCount == 2)
    await dictation.stop()
}

@MainActor @Test func staleSendFailureFromEndedCallDoesNotDisruptSubsequentCall() async throws {
    let fakeAudio = FakeCallAudio()
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-stale-send", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    let sayGate = AsyncStream.makeStream(of: Void.self)
    let enteredCall1Say = TestFlag()
    let call1SayFinished = TestFlag()
    service.pauseSay = { text in
        guard text == "From call one" else { return }
        enteredCall1Say.mark()
        for await _ in sayGate.stream { break }
        call1SayFinished.mark()
        throw TranscribeError.failed("Call one network drop")
    }

    // Call 1 sends a transcript whose network request suspends.
    await chat.startCall()
    fakeAudio.nextTranscript = "From call one"
    fakeAudio.emit(.vad(.speech))
    fakeAudio.emit(.vad(.silence))
    await waitUntil { enteredCall1Say.isSet }
    #expect(call.sending)

    // End Call 1 and start Call 2 while Call 1's send is still in flight.
    await call.end()
    await chat.startCall()
    #expect(call.active)

    // Call 2 begins playing a reply and capturing user speech.
    fakeAudio.blockSpeak = true
    chat.apply(.text(text: "Call two speaking. "))
    await waitUntil { call.snapshot.playing }
    let discardBefore = fakeAudio.discardCount
    let hushBefore = fakeAudio.hushCount

    // Now Call 1's stale send fails asynchronously.
    sayGate.continuation.yield(())
    sayGate.continuation.finish()
    await waitUntil { call1SayFinished.isSet }
    for _ in 0..<20 { await Task.yield() }

    // Call 2 must keep playing cleanly with no discard, hush, or failure error from Call 1.
    #expect(call.active)
    #expect(call.snapshot.playing)
    #expect(call.error == nil)
    #expect(fakeAudio.discardCount == discardBefore)
    #expect(fakeAudio.hushCount == hushBefore)

    await call.end()
}

@MainActor @Test func voiceNoteBubblePauseResumesInPlaceAndFormatsElapsedTotalClock() async throws {
    let fakeRecorder = FakeVoiceNoteService()
    fakeRecorder.initialPlayProgress = 0.35
    let noteModel = VoiceNoteModel(service: fakeRecorder)
    let service = FakeService()
    let fileA = "voice-12s.m4a"
    let fileB = "voice-6s.m4a"
    noteModel.cacheAudio(Data("audio-a".utf8), for: fileA)
    noteModel.cacheAudio(Data("audio-b".utf8), for: fileB)

    // Tap 1: starts playback and reports progress 0.35 (4s of 12s).
    await noteModel.togglePlayback(filename: fileA, threadId: "t-analyst", chatService: service)
    await waitUntil { noteModel.playbackProgress == 0.35 }
    #expect(noteModel.playingFile == fileA)
    #expect(noteModel.pausedFile == nil)
    #expect(noteModel.progress(for: fileA) == 0.35)
    #expect(VoiceBubble.clockText(seconds: 12, progress: noteModel.progress(for: fileA)) == "0:04 / 0:12")

    // Tap 2: pauses in place without resetting progress.
    let stopsBeforePause = fakeRecorder.stopPlayCount
    await noteModel.togglePlayback(filename: fileA, threadId: "t-analyst", chatService: service)
    #expect(noteModel.playingFile == nil)
    #expect(noteModel.pausedFile == fileA)
    #expect(noteModel.progress(for: fileA) == 0.35)
    #expect(fakeRecorder.pausePlayCount == 1)
    #expect(fakeRecorder.stopPlayCount == stopsBeforePause)

    // Tap 3: resumes from paused position instead of restarting from 0.
    await noteModel.togglePlayback(filename: fileA, threadId: "t-analyst", chatService: service)
    #expect(noteModel.playingFile == fileA)
    #expect(noteModel.pausedFile == nil)
    #expect(fakeRecorder.resumePlayCount == 1)
    #expect(fakeRecorder.playCount == 1)
    #expect(noteModel.progress(for: fileA) == 0.35)

    fakeRecorder.emitProgress(0.75, stillPlaying: true)
    await waitUntil { noteModel.playbackProgress == 0.75 }
    #expect(VoiceBubble.clockText(seconds: 12, progress: noteModel.progress(for: fileA)) == "0:09 / 0:12")

    // Finishing resets playback back to 0:00 / total.
    fakeRecorder.emitProgress(1.0, stillPlaying: false)
    await waitUntil { noteModel.playingFile == nil }
    #expect(noteModel.pausedFile == nil)
    #expect(noteModel.progress(for: fileA) == 0)
    #expect(VoiceBubble.clockText(seconds: 12, progress: noteModel.progress(for: fileA)) == "0:00 / 0:12")

    // Switching to another bubble while paused resets the first bubble and starts the second.
    await noteModel.togglePlayback(filename: fileA, threadId: "t-analyst", chatService: service)
    await waitUntil { noteModel.playbackProgress == 0.35 }
    await noteModel.togglePlayback(filename: fileA, threadId: "t-analyst", chatService: service)
    #expect(noteModel.pausedFile == fileA)

    await noteModel.togglePlayback(filename: fileB, threadId: "t-analyst", chatService: service)
    #expect(noteModel.playingFile == fileB)
    #expect(noteModel.pausedFile == nil)
    #expect(noteModel.progress(for: fileA) == 0)
    #expect(VoiceBubble.clockText(seconds: 75, progress: 0.5) == "0:37 / 1:15")
    #expect(VoiceBubble.clockText(seconds: 12, progress: 1.0) == "0:12 / 0:12")
}

@MainActor @Test func overlappingPreviousReplyPlaybackDoesNotSuppressNextStreamingReplyOnNoise() async throws {
    let fakeAudio = FakeCallAudio()
    fakeAudio.blockSpeak = true
    fakeAudio.takeError = TranscribeError.emptyAudio
    let call = CallModel(audio: fakeAudio, pauseWait: { _ in await Task.yield() })
    let service = FakeService()
    let chat = ChatModel(id: "t-analyst", title: "Kestrel", persona: Fixtures.analyst, service: service, call: call)

    await chat.startCall()

    // Reply 1 finishes streaming and lands its final item, while audio playback is deterministically held active.
    chat.apply(.text(text: "First answer. "))
    await waitUntil { fakeAudio.spokenLines.count == 1 && call.snapshot.playing }
    chat.apply(.item(item: Fixtures.item(501, .agent(text: "First answer."))))
    for _ in 0..<5 { await Task.yield() }
    #expect(call.snapshot.playing)

    // Reply 2 starts with an unspoken prefix while Reply 1 is still deterministically playing.
    chat.apply(.text(text: "Do not "))

    // Background noise opens the mic: Reply 1 is hushed, but Reply 2 has NOT spoken yet so it must NOT be suppressed.
    let hushBefore = fakeAudio.hushCount
    fakeAudio.emit(.vad(.speech))
    await waitUntil { call.snapshot.speaking && !call.snapshot.playing && fakeAudio.hushCount > hushBefore }
    chat.apply(.text(text: "delete. "))
    #expect(fakeAudio.spokenLines.count == 1)

    // Noise ends with empty audio -> Reply 2 plays in full as "Do not delete.".
    fakeAudio.blockSpeak = false
    fakeAudio.emit(.vad(.silence))
    await waitUntil { fakeAudio.spokenLines.count == 2 }
    chat.apply(.item(item: Fixtures.item(502, .agent(text: "Do not delete."))))
    await waitUntil { !call.snapshot.playing }
    #expect(fakeAudio.spokenLines.map(\.text) == ["First answer.", "Do not delete."])

    await call.end()
}

@MainActor @Test func voiceNotePlaybackDownloadCompletingDuringRecordingNeverStartsPlayback() async throws {
    let fakeRecorder = FakeVoiceNoteService()
    let noteModel = VoiceNoteModel(service: fakeRecorder)
    let service = FakeService()
    let remoteFile = "voice-8s.m4a"
    let cachedFile = "voice-4s.m4a"
    service.filesByName[remoteFile] = Data("remote-audio".utf8)
    noteModel.cacheAudio(Data("cached-audio".utf8), for: cachedFile)

    let downloadGate = AsyncStream.makeStream(of: Void.self)
    let downloadStarted = TestFlag()
    service.pauseFile = { _ in
        downloadStarted.mark()
        for await _ in downloadGate.stream { break }
    }

    // Start an uncached bubble download; playingFile and pausedFile are both nil while downloading.
    let pendingPlayback = Task {
        await noteModel.togglePlayback(filename: remoteFile, threadId: "t-analyst", chatService: service)
    }
    await waitUntil { downloadStarted.isSet }
    #expect(noteModel.playingFile == nil)
    #expect(noteModel.pausedFile == nil)

    // Begin recording while the download is still in flight, then let the download finish.
    await noteModel.beginHold()
    #expect(noteModel.isRecording)
    downloadGate.continuation.yield(())
    downloadGate.continuation.finish()
    await pendingPlayback.value

    // Pending download must NOT start playback during recording.
    #expect(noteModel.playingFile == nil)
    #expect(noteModel.pausedFile == nil)
    #expect(fakeRecorder.playCount == 0)
    #expect(noteModel.isRecording)

    // Direct playback taps during holding and locked recording are also ignored.
    await noteModel.togglePlayback(filename: cachedFile, threadId: "t-analyst", chatService: service)
    #expect(noteModel.playingFile == nil)
    #expect(fakeRecorder.playCount == 0)

    await noteModel.updateDrag(CGSize(width: 0, height: -120))
    #expect(noteModel.phase == .locked)
    await noteModel.togglePlayback(filename: cachedFile, threadId: "t-analyst", chatService: service)
    #expect(noteModel.playingFile == nil)
    #expect(fakeRecorder.playCount == 0)

    // Once recording ends, playback works normally again.
    await noteModel.cancel()
    #expect(noteModel.phase == .idle)
    await noteModel.togglePlayback(filename: cachedFile, threadId: "t-analyst", chatService: service)
    #expect(noteModel.playingFile == cachedFile)
    #expect(fakeRecorder.playCount == 1)
}

#if os(macOS)
    @MainActor @Test func voiceViewsRenderCleanlyInDarkAndLight() {
        let call = CallModel(audio: FakeCallAudio())
        for palette in [Palette.cooeeDark, Palette.cooeeLight] {
            let look = Look(palette: palette, still: true)
            let screen = CallScreen(call: call, persona: Fixtures.analyst, title: "Kestrel")
                .environment(\.look, look)
                .frame(width: 420, height: 640)
            let r1 = ImageRenderer(content: screen)
            r1.scale = 1
            #expect(r1.cgImage != nil)

            let notes = VStack(spacing: 12) {
                CallBanner(call: call, title: "Kestrel")
                DictationBar(text: "Checking Q2 numbers", level: 0.4, stop: {}, send: {})
                RecordingBar(clock: "0:07,4", dragX: -12)
                LockedBar(clock: "0:12,0", bars: [0.3, 0.7, 0.5], cancel: {}, stopToDraft: {}, send: {})
                UntranscribedBar(seconds: 12, discard: {}, edit: {}, retry: {})
                VoiceBubble(seconds: 12, playing: true, progress: 0.35, transcript: "Hello bird", toggle: {})
                VoiceBubble(seconds: 12, playing: false, progress: 0.35, transcript: "Paused bird", toggle: {})
            }
            .padding()
            .environment(\.look, look)
            .frame(width: 400)
            let r2 = ImageRenderer(content: notes)
            r2.scale = 1
            #expect(r2.cgImage != nil)
        }
    }
#endif
