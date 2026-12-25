// Single voice-processed `AVAudioEngine` for live calls: hardware AEC, 320 ms pre-roll ring buffer,
// off-main-actor Silero/adaptive VAD -> Rust `VoiceGateHandle` & `VoiceMeterHandle`, and streaming TTS.
import AVFoundation
import CooeeFFI
import Foundation

/// Signals emitted by `CallAudioService` to `CallModel`.
public enum CallSignal: Sendable, Equatable {
    case vad(VadEdge)
    case segmentReady
    case level(Float)
    case outputLevel(Float)
    case interrupted
    case resumed
    case routeChanged(AudioRoute)
    case error(String)
}

/// Abstract audio I/O for a live voice call (mocked cleanly in Swift unit tests).
public protocol CallAudioService: Sendable {
    func start(turns: TurnsConfig, speaker: Bool) async throws -> AsyncStream<CallSignal>
    func stop() async
    func resume() async throws
    func setMuted(_ muted: Bool) async
    func setSpeaker(_ enabled: Bool) async throws
    func setPlaying(_ playing: Bool) async
    func take(useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String]) async throws -> String
    func takeSegment(useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String]) async throws -> String
    func discard() async
    func speak(_ line: SpokenLine) async throws
    func hush() async
}

extension CallAudioService {
    public func takeSegment(
        useWhisper: Bool, modelFolder: URL?, locale: Locale, hints: [String]
    ) async throws -> String {
        try await take(useWhisper: useWhisper, modelFolder: modelFolder, locale: locale, hints: hints)
    }
}

/// Live single-engine duplex call audio controller with hardware AEC and pre-roll capture.
public actor LiveCallAudioEngine: CallAudioService {
    internal static let frameSize = 512 // 32 ms at 16 kHz
    internal static let frameMs: UInt32 = 32
    internal static let preRollCapacity = 5_120 // 320 ms at 16 kHz
    public static let defaultMaxSegmentSamples = 16_000 * 60 // 60 s segment rollover

    internal let session: AudioSessionController
    internal let detector: SpeechDetector
    internal let synthesizer: SpeechSynthesizer
    internal let whisperRuntime: WhisperRuntime?
    internal let appleFallback: SpeechTranscriber
    internal let maxSegmentSamples: Int
    private let requestMicPermission: @Sendable () async -> Bool
    private let validateInputFormat: @Sendable (AVAudioFormat) throws -> AVAudioFormat

    internal var continuation: AsyncStream<CallSignal>.Continuation?
    internal private(set) var engine: AVAudioEngine?
    private var player: CallAudioPlayer?
    private var resampler = AudioResampler()
    internal var gate: VoiceGateHandle?
    internal var meter = VoiceMeterHandle()
    internal var startToken: UInt64 = 0
    internal var activeToken: UInt64?
    internal var muted = false
    private var speakerEnabled = true
    internal var playingOutput = false
    internal var replyPlaying = false
    internal var pendingFrame: [Float] = []
    internal var preRoll: [Float] = []
    internal var utterance: [Float] = []
    internal var completedSegments: [[Float]] = []
    internal var capturing = false
    private var speakTask: Task<Void, Never>?
    private var sessionTask: Task<Void, Never>?
    private var ingestTask: Task<Void, Never>?
    internal var interrupted = false
    internal var rebuilding = false
    internal var deviceWatch: NSObjectProtocol?
    private var audioContinuation: AsyncStream<[Float]>.Continuation?

    public init(
        session: AudioSessionController = .shared,
        detector: SpeechDetector = CoreMLSileroDetector(),
        synthesizer: SpeechSynthesizer = KokoroSynthesizer(),
        whisperRuntime: WhisperRuntime? = WhisperKitTranscriber.defaultRuntime(),
        appleFallback: SpeechTranscriber = AppleSpeechTranscriber(),
        maxSegmentSamples: Int = LiveCallAudioEngine.defaultMaxSegmentSamples,
        requestMicPermission: (@Sendable () async -> Bool)? = nil,
        validateInputFormat: (@Sendable (AVAudioFormat) throws -> AVAudioFormat)? = nil
    ) {
        self.session = session
        self.detector = detector
        self.synthesizer = synthesizer
        self.whisperRuntime = whisperRuntime
        self.appleFallback = appleFallback
        self.maxSegmentSamples = max(Self.frameSize, maxSegmentSamples)
        self.requestMicPermission = requestMicPermission ?? { await AudioSessionController.requestMicrophonePermission() }
        self.validateInputFormat = validateInputFormat ?? AudioResampler.validateInputFormat
    }

    internal func isCurrentSession(_ token: UInt64) -> Bool {
        startToken == token && activeToken == token
    }

    internal func hasActiveEngine() -> Bool { engine != nil }
    internal func hasRunningEngine() -> Bool { engine?.isRunning == true }

    public func start(turns: TurnsConfig, speaker: Bool) async throws -> AsyncStream<CallSignal> {
        startToken &+= 1
        let token = startToken
        activeToken = token
        await stopInternal()
        guard isCurrentSession(token) else { throw CancellationError() }
        let permitted = await requestMicPermission()
        guard isCurrentSession(token) else { throw CancellationError() }
        guard permitted else {
            activeToken = nil
            throw TranscribeError.microphoneUnauthorized
        }
        speakerEnabled = speaker
        do {
            try await session.configureForCall(speaker: speaker)
        } catch {
            if activeToken == token { activeToken = nil }
            throw error
        }
        guard isCurrentSession(token) else {
            if activeToken == nil { await session.deactivate(owner: .call) }
            throw CancellationError()
        }
        await resetCallPipeline(turns: turns)
        guard isCurrentSession(token) else {
            if activeToken == nil { await session.deactivate(owner: .call) }
            throw CancellationError()
        }

        let (stream, cont) = AsyncStream.makeStream(of: CallSignal.self)
        continuation = cont
        do {
            try startEngineGraph(cont: cont)
        } catch {
            continuation?.finish(); continuation = nil
            if activeToken == token {
                activeToken = nil
                await session.deactivate(owner: .call)
            }
            throw error
        }

        let notices = session.notices()
        sessionTask = Task { [weak self] in
            for await notice in notices {
                guard !Task.isCancelled, let self else { break }
                await self.forwardNotice(notice, token: token, cont: cont)
            }
        }
        return stream
    }

    public func resume() async throws {
        guard let cont = continuation, let token = activeToken, isCurrentSession(token) else { return }
        let permitted = await requestMicPermission()
        guard isCurrentSession(token), continuation != nil else { return }
        guard permitted else { throw TranscribeError.microphoneUnauthorized }
        try await session.configureForCall(speaker: speakerEnabled)
        guard isCurrentSession(token), continuation != nil else {
            if activeToken == nil { await session.deactivate(owner: .call) }
            return
        }
        await detector.reset()
        guard isCurrentSession(token), continuation != nil else {
            if activeToken == nil { await session.deactivate(owner: .call) }
            return
        }
        gate?.reset()
        clearCaptureBuffers(keepingCapacity: true)
        interrupted = false
        guard engine?.isRunning != true else { return }
        // The audio device may have changed meanwhile, so the graph is built again for the one there is now.
        try restartEngineGraph(cont: cont)
    }

    private func forwardNotice(
        _ notice: SessionNotice, token: UInt64, cont: AsyncStream<CallSignal>.Continuation
    ) {
        guard isCurrentSession(token) else { return }
        switch notice {
        case .interrupted:
            handleInterrupted()
            cont.yield(.interrupted)
        case .resumed: cont.yield(.resumed)
        case .routeChanged(let route): cont.yield(.routeChanged(route))
        }
    }

    internal func resetCallPipeline(turns: TurnsConfig) async {
        await detector.reset()
        gate = VoiceGateHandle(turns: turns)
        meter.reset()
        muted = false
        playingOutput = false
        replyPlaying = false
        clearCaptureBuffers(keepingCapacity: true)
    }

    internal func clearCaptureBuffers(keepingCapacity: Bool) {
        pendingFrame.removeAll(keepingCapacity: keepingCapacity)
        preRoll.removeAll(keepingCapacity: keepingCapacity)
        utterance.removeAll(keepingCapacity: keepingCapacity)
        completedSegments.removeAll(keepingCapacity: keepingCapacity)
        capturing = false
    }

    internal func restartEngineGraph(cont: AsyncStream<CallSignal>.Continuation) throws {
        tearDownEngineGraph()
        try startEngineGraph(cont: cont)
    }

    private func startEngineGraph(cont: AsyncStream<CallSignal>.Continuation) throws {
        let eng = AVAudioEngine()
        let input = eng.inputNode
        try? input.setVoiceProcessingEnabled(true)
        let tapFormat: AVAudioFormat
        do {
            tapFormat = try validatedTapFormat(for: input)
        } catch {
            try? input.setVoiceProcessingEnabled(false)
            tapFormat = try validatedTapFormat(for: input)
        }
        let outPlayer = CallAudioPlayer { cont.yield(.outputLevel($0)) }
        outPlayer.attach(to: eng, sampleRate: 24_000)
        installInputTap(on: input, format: tapFormat)
        eng.prepare()
        do {
            try eng.start()
        } catch {
            input.removeTap(onBus: 0)
            audioContinuation?.finish(); audioContinuation = nil
            ingestTask?.cancel(); ingestTask = nil
            throw error
        }
        engine = eng
        player = outPlayer
        followDevice(of: eng)
    }

    private func validatedTapFormat(for input: AVAudioInputNode) throws -> AVAudioFormat {
        #if os(iOS)
            guard AVAudioSession.sharedInstance().isInputAvailable else {
                throw TranscribeError.microphoneUnavailable
            }
        #endif
        _ = try validateInputFormat(input.inputFormat(forBus: 0))
        return try validateInputFormat(input.outputFormat(forBus: 0))
    }

    private func tearDownEngineGraph() {
        forgetDevice()
        audioContinuation?.finish(); audioContinuation = nil
        ingestTask?.cancel(); ingestTask = nil
        player?.hush()
        if let eng = engine {
            eng.inputNode.removeTap(onBus: 0)
            eng.stop()
        }
        engine = nil
        player = nil
    }

    private func handleInterrupted() {
        interrupted = true
        playingOutput = false
        replyPlaying = false
        clearCaptureBuffers(keepingCapacity: true)
        player?.hush()
    }

    private func installInputTap(on input: AVAudioInputNode, format tapFormat: AVAudioFormat) {
        let (audioStream, audioCont) = AsyncStream.makeStream(of: [Float].self)
        audioContinuation = audioCont
        ingestTask = Task { [weak self] in
            for await samples in audioStream {
                guard !Task.isCancelled, let self else { break }
                await self.ingest(samples: samples)
            }
        }
        let localResampler = resampler
        input.installTap(onBus: 0, bufferSize: 1024, format: tapFormat) { buffer, _ in
            let (samples, _) = localResampler.convert(buffer)
            guard !samples.isEmpty else { return }
            audioCont.yield(samples)
        }
    }

    public func stop() async {
        startToken &+= 1
        activeToken = nil
        await stopInternal()
    }

    private func stopInternal() async {
        speakTask?.cancel(); speakTask = nil
        sessionTask?.cancel(); sessionTask = nil
        continuation?.finish(); continuation = nil
        muted = false; playingOutput = false; replyPlaying = false; interrupted = false
        tearDownEngineGraph()
        gate = nil
        clearCaptureBuffers(keepingCapacity: false)
        await session.deactivate(owner: .call)
    }

    public func setMuted(_ muted: Bool) async {
        self.muted = muted
        if muted {
            clearCaptureBuffers(keepingCapacity: true)
            gate?.reset()
            continuation?.yield(.level(0))
        }
    }

    public func setSpeaker(_ enabled: Bool) async throws {
        speakerEnabled = enabled
        try await session.setSpeaker(enabled)
    }

    public func setPlaying(_ playing: Bool) async { replyPlaying = playing }

    public func speak(_ line: SpokenLine) async throws {
        guard player != nil, let token = activeToken, isCurrentSession(token) else { return }
        playingOutput = true
        defer { if startToken == token { playingOutput = false } }
        for try await chunk in synthesizer.synthesize(line) {
            if Task.isCancelled || !isCurrentSession(token) { break }
            player?.schedule(chunk)
        }
        if !Task.isCancelled && isCurrentSession(token) { await player?.waitUntilDrained() }
    }

    public func hush() async {
        speakTask?.cancel(); speakTask = nil
        playingOutput = false; replyPlaying = false
        player?.hush()
    }
}
