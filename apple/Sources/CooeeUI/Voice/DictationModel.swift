// Live composer dictation backed by Rust `DictationHandle` (`cooee_core::voice::Voice` reducer)
// with Stop and Send actions and owner/persona name hints.
import AVFoundation
import CooeeFFI
import Foundation
import Observation
import Speech

/// Events emitted by a live dictation recognizer.
public enum DictationSignal: Sendable, Equatable {
    case heard(settled: String, pending: String)
    case rms(Float)
    case finished
    case error(String)
}

/// Abstract audio/STT recognizer for composer dictation (mocked in tests).
public protocol DictationService: Sendable {
    func start(locale: Locale, hints: [String], onSignal: @escaping @Sendable (DictationSignal) -> Void) async throws
    func stop() async
}

/// Live `AVAudioEngine` + `SFSpeechAudioBufferRecognitionRequest` dictation service.
public actor LiveDictationService: DictationService {
    private let session: AudioSessionController
    private let requestMicPermission: @Sendable () async -> Bool
    private let requestAuth: @Sendable () async -> Bool
    private let recognizerProvider: @Sendable (Locale) -> SFSpeechRecognizer?
    private let validateInputFormat: @Sendable (AVAudioFormat) throws -> AVAudioFormat
    private var engine: AVAudioEngine?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var startToken: UInt64 = 0

    public init(
        session: AudioSessionController = .shared,
        requestMicPermission: (@Sendable () async -> Bool)? = nil,
        requestAuth: (@Sendable () async -> Bool)? = nil,
        recognizerProvider: (@Sendable (Locale) -> SFSpeechRecognizer?)? = nil,
        validateInputFormat: (@Sendable (AVAudioFormat) throws -> AVAudioFormat)? = nil
    ) {
        self.session = session
        self.requestMicPermission = requestMicPermission ?? { await AudioSessionController.requestMicrophonePermission() }
        self.requestAuth = requestAuth ?? { await AppleSpeechTranscriber.requestAuthorization() }
        self.recognizerProvider = recognizerProvider ?? { AppleSpeechTranscriber.onDeviceRecognizer(for: $0) }
        self.validateInputFormat = validateInputFormat ?? AudioResampler.validateInputFormat
    }

    public func start(
        locale: Locale, hints: [String], onSignal: @escaping @Sendable (DictationSignal) -> Void
    ) async throws {
        startToken &+= 1
        let token = startToken
        await stopInternal()
        guard startToken == token else { return }
        guard await requestMicPermission() else { throw TranscribeError.microphoneUnauthorized }
        guard startToken == token else { return }
        guard await requestAuth() else { throw TranscribeError.unauthorized }
        guard startToken == token else { return }
        guard let recognizer = recognizerProvider(locale),
            recognizer.isAvailable,
            recognizer.supportsOnDeviceRecognition
        else {
            throw TranscribeError.recognizerUnavailable
        }
        try await session.configureForRecording(owner: .dictation)
        guard startToken == token else {
            await session.deactivate(owner: .dictation)
            return
        }

        let req = SFSpeechAudioBufferRecognitionRequest()
        req.shouldReportPartialResults = true
        req.requiresOnDeviceRecognition = true
        if !hints.isEmpty { req.contextualStrings = hints }

        let eng: AVAudioEngine
        do {
            eng = try startEngine(request: req, onSignal: onSignal)
        } catch {
            await session.deactivate(owner: .dictation)
            throw error
        }

        engine = eng
        request = req
        task = recognizer.recognitionTask(with: req) { [weak self] result, error in
            let formatted = result?.bestTranscription.formattedString
            let isFinal = result?.isFinal ?? false
            let errorMessage = error?.localizedDescription
            Task {
                await self?.handleRecognitionUpdate(
                    token: token, text: formatted, isFinal: isFinal, errorMessage: errorMessage, onSignal: onSignal)
            }
        }
    }

    private func startEngine(
        request req: SFSpeechAudioBufferRecognitionRequest,
        onSignal: @escaping @Sendable (DictationSignal) -> Void
    ) throws -> AVAudioEngine {
        #if os(iOS)
            guard AVAudioSession.sharedInstance().isInputAvailable else {
                throw TranscribeError.microphoneUnavailable
            }
        #endif
        let eng = AVAudioEngine()
        let input = eng.inputNode
        _ = try validateInputFormat(input.inputFormat(forBus: 0))
        let format = try validateInputFormat(input.outputFormat(forBus: 0))
        let resampler = AudioResampler()
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
            req.append(buffer)
            let (_, rms) = resampler.convert(buffer)
            onSignal(.rms(rms))
        }
        eng.prepare()
        do {
            try eng.start()
        } catch {
            input.removeTap(onBus: 0)
            throw error
        }
        return eng
    }

    public func stop() async {
        startToken &+= 1
        await stopInternal()
    }

    internal func beginTestSession() async throws -> UInt64 {
        startToken &+= 1
        try await session.configureForRecording(owner: .dictation)
        return startToken
    }

    internal func startEngineForTesting(onSignal: @escaping @Sendable (DictationSignal) -> Void) async throws {
        try await session.configureForRecording(owner: .dictation)
        let req = SFSpeechAudioBufferRecognitionRequest()
        do {
            engine = try startEngine(request: req, onSignal: onSignal)
            request = req
        } catch {
            await session.deactivate(owner: .dictation)
            throw error
        }
    }

    internal func handleRecognitionUpdate(
        token: UInt64,
        text: String?,
        isFinal: Bool,
        errorMessage: String?,
        onSignal: @escaping @Sendable (DictationSignal) -> Void
    ) async {
        guard startToken == token else { return }
        if let text {
            if isFinal {
                onSignal(.heard(settled: text, pending: ""))
                onSignal(.finished)
                startToken &+= 1
                await stopInternal()
                return
            }
            onSignal(.heard(settled: "", pending: text))
            if let errorMessage {
                onSignal(.error(errorMessage))
                startToken &+= 1
                await stopInternal()
            }
        } else if let errorMessage {
            onSignal(.error(errorMessage))
            startToken &+= 1
            await stopInternal()
        }
    }

    private func stopInternal() async {
        task?.cancel()
        task = nil
        request?.endAudio()
        request = nil
        if let eng = engine {
            eng.inputNode.removeTap(onBus: 0)
            eng.stop()
        }
        engine = nil
        await session.deactivate(owner: .dictation)
    }
}

/// Composer dictation state machine (`@Observable`) backed by Rust `DictationHandle`.
@MainActor @Observable
public final class DictationModel {
    public private(set) var active = false
    public private(set) var text = ""
    public private(set) var level: Float = 0
    public var error: String?

    @ObservationIgnored private let handle = DictationHandle()
    @ObservationIgnored private let service: DictationService
    @ObservationIgnored private let locale: Locale
    @ObservationIgnored internal var canStartCapture: (@MainActor () -> Bool)?
    @ObservationIgnored private var startGeneration: UInt64 = 0
    @ObservationIgnored private var stopTask: Task<Void, Never>?

    public init(service: DictationService = LiveDictationService(), locale: Locale = .current) {
        self.service = service
        self.locale = locale
    }

    public var isCapturing: Bool { active }

    /// Starts dictation using Rust `DictationHandle.toggle()`.
    public func start(hints: [String] = []) async {
        guard !active, canStartCapture?() ?? true else { return }
        startGeneration &+= 1
        let gen = startGeneration
        error = nil
        let actions = handle.toggle()
        syncSnapshot()
        if let pendingStop = stopTask {
            stopTask = nil
            await pendingStop.value
            guard startGeneration == gen, active else { return }
        }
        if actions.contains(.start) {
            do {
                try await service.start(locale: locale, hints: hints) { [weak self] signal in
                    Task { @MainActor [weak self] in self?.apply(signal, generation: gen) }
                }
                guard startGeneration == gen, active else {
                    if !active { await scheduleStop().value }
                    return
                }
            } catch {
                guard startGeneration == gen else { return }
                _ = handle.cancel()
                syncSnapshot()
                self.error = error.localizedDescription
            }
        }
    }

    /// Stops dictation without sending via Rust `DictationHandle.cancel()`.
    public func stop() async {
        startGeneration &+= 1
        error = nil
        let pendingStop = stopTask
        stopTask = nil
        guard active else {
            await pendingStop?.value
            return
        }
        _ = handle.cancel()
        syncSnapshot()
        await pendingStop?.value
        await service.stop()
    }

    /// Synchronously cancels active dictation and stops the recognizer asynchronously (used on chat close).
    public func close() {
        startGeneration &+= 1
        error = nil
        guard active else { return }
        _ = handle.cancel()
        syncSnapshot()
        _ = scheduleStop()
    }

    /// Stops dictation via Rust `DictationHandle.toggle()` and delivers the heard text if non-empty.
    public func send(deliver: (String) async -> Void) async {
        startGeneration &+= 1
        guard active else { return }
        let actions = handle.toggle()
        syncSnapshot()
        let pendingStop = stopTask
        stopTask = nil
        await pendingStop?.value
        await service.stop()
        for action in actions {
            if case .send(let spoken) = action {
                await deliver(spoken)
            }
        }
    }

    @discardableResult
    private func scheduleStop() -> Task<Void, Never> {
        let service = self.service
        let previous = stopTask
        let stop = Task {
            await previous?.value
            await service.stop()
        }
        stopTask = stop
        return stop
    }

    private func apply(_ signal: DictationSignal, generation: UInt64) {
        guard startGeneration == generation, active else { return }
        switch signal {
        case .heard(let settled, let pending):
            let snap = handle.hear(settled: settled, pending: pending)
            active = snap.active
            text = snap.text
            level = snap.level
        case .rms(let rms):
            level = handle.feedRms(rms: rms)
        case .finished:
            startGeneration &+= 1
            level = 0
            if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                _ = handle.cancel()
                syncSnapshot()
            }
            _ = scheduleStop()
        case .error(let reason):
            startGeneration &+= 1
            _ = handle.cancel()
            syncSnapshot()
            error = reason
            _ = scheduleStop()
        }
    }

    private func syncSnapshot() {
        let snap = handle.snapshot()
        active = snap.active
        text = snap.text
        level = snap.level
    }
}
