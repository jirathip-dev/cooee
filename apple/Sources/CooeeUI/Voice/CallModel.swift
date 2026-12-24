// Live voice call shell (`@Observable`): executes commands from Rust `TurnEngineHandle`,
// coordinates `CallAudioService` + `SpeechModelStore`, and renders live transcript & levels.
import CooeeFFI
import Foundation
import Observation

/// One line shown in the call overlay's live transcript.
public struct CallLine: Identifiable, Equatable, Sendable {
    public let id: UUID
    public let fromYou: Bool
    public let text: String

    public init(id: UUID = UUID(), fromYou: Bool, text: String) {
        self.id = id
        self.fromYou = fromYou
        self.text = text
    }
}

/// Coordinates a full-duplex voice call for one chat thread.
@MainActor @Observable
public final class CallModel {
    public internal(set) var active = false
    public private(set) var starting = false
    public var minimized = false
    public internal(set) var muted = false
    public internal(set) var speaker = true
    public internal(set) var startedAt: Date?
    public internal(set) var inputLevel: Float = 0
    public internal(set) var outputLevel: Float = 0
    public internal(set) var route: AudioRoute = .speaker
    public internal(set) var transcript: [CallLine] = []
    public internal(set) var speakingLine = ""
    public internal(set) var activeTool: String?
    public internal(set) var modelNote: String?
    public internal(set) var error: String?
    public internal(set) var catalog: SpeechCatalog?
    public internal(set) var sending = false
    public internal(set) var snapshot: TurnSnapshot

    @ObservationIgnored internal let audio: CallAudioService
    @ObservationIgnored internal let store: SpeechModelStore
    @ObservationIgnored private let defaultWaitMs: UInt32
    @ObservationIgnored internal let pauseWait: @Sendable (UInt32) async -> Void
    @ObservationIgnored internal var engine: TurnEngineHandle
    @ObservationIgnored internal var threadId: String?
    @ObservationIgnored internal weak var service: ChatService?
    @ObservationIgnored internal var isWorking: @MainActor () -> Bool = { false }
    @ObservationIgnored internal var canStartCapture: (@MainActor () -> Bool)?
    @ObservationIgnored internal var languages: [String] = ["en"]
    @ObservationIgnored internal var locale: Locale = .current
    @ObservationIgnored internal var hints: [String] = []
    @ObservationIgnored internal var voiceEngine: VoiceEngine = .kokoro
    @ObservationIgnored internal var voiceId: String?
    @ObservationIgnored internal var readyModelFolder: URL?
    @ObservationIgnored internal var signalTask: Task<Void, Never>?
    @ObservationIgnored internal var pauseTask: Task<Void, Never>?
    @ObservationIgnored internal var modelDownloadTask: Task<Void, Never>?
    @ObservationIgnored internal var takeTasks: [UUID: Task<Void, Never>] = [:]
    @ObservationIgnored internal var lastTakeTask: Task<Void, Never>?
    @ObservationIgnored internal var lastSegmentTask: Task<Void, Never>?
    @ObservationIgnored internal var pendingSegments: [String] = []
    @ObservationIgnored internal var takeGeneration: UInt64 = 0
    @ObservationIgnored internal var playTask: Task<Void, Never>?
    @ObservationIgnored internal var spokenQueue: [SpokenLine] = []
    @ObservationIgnored internal var playGeneration: UInt64 = 0
    @ObservationIgnored private var startingGeneration: UInt64?
    @ObservationIgnored internal var startGeneration: UInt64 = 0
    @ObservationIgnored private var stopTask: Task<Void, Never>?

    public init(
        audio: CallAudioService = LiveCallAudioEngine(),
        store: SpeechModelStore = .shared,
        waitMs: UInt32 = turnsWaitMs(turns: defaultTurns(pauseMs: nil)),
        pauseWait: @escaping @Sendable (UInt32) async -> Void = { ms in
            try? await Task.sleep(for: .milliseconds(Int(ms)))
        }
    ) {
        self.audio = audio
        self.store = store
        self.defaultWaitMs = waitMs
        self.pauseWait = pauseWait
        self.engine = TurnEngineHandle(waitMs: waitMs)
        self.snapshot = engine.snapshot()
    }

    public var isCapturing: Bool { active || starting }
    public var transcribing: Bool { snapshot.pendingTakes > 0 }
    public var audioLevel: Float { max(inputLevel, outputLevel) }

    public var mood: BirdMood {
        if snapshot.playing { return .speaking }
        if sending || transcribing { return .working }
        if snapshot.speaking || snapshot.waiting { return .thinking }
        return .idle
    }

    public func clearError() { error = nil }

    public func start(
        threadId: String,
        service: ChatService?,
        languages: [String] = CallModel.preferredLanguages(),
        locale: Locale = .current,
        hints: [String] = [],
        isWorking: @escaping @MainActor () -> Bool = { false },
        joining: @MainActor () -> TurnState? = { nil }
    ) async {
        guard !active else { minimized = false; return }
        guard startingGeneration == nil, canStartCapture?() ?? true else { return }
        startGeneration &+= 1
        let gen = startGeneration
        startingGeneration = gen; starting = true
        defer { if startingGeneration == gen { startingGeneration = nil; starting = false } }

        self.threadId = threadId; self.service = service; self.isWorking = isWorking
        self.languages = languages.isEmpty ? ["en"] : languages; self.locale = locale; self.hints = hints
        transcript = []; speakingLine = ""; activeTool = nil; modelNote = nil; error = nil
        muted = false; minimized = false; sending = false; pendingSegments.removeAll()

        let turns = await loadCatalog(service: service, generation: gen)
        guard startGeneration == gen else { return }
        if let pendingStop = stopTask {
            stopTask = nil
            await pendingStop.value
            guard startGeneration == gen else { return }
        }
        run(engine.reduce(event: .configureSpeech(languages: self.languages, engine: voiceEngine, voice: voiceId)))

        do {
            let signals = try await audio.start(turns: turns, speaker: speaker)
            guard startGeneration == gen else {
                if !active && startingGeneration == nil { await audio.stop() }
                return
            }
            await audio.setMuted(false)
            guard startGeneration == gen else {
                if !active && startingGeneration == nil { await audio.stop() }
                return
            }
            error = nil; active = true; startedAt = .now
            // Deltas before this point were dropped: without them the first spoken line is a trailing fragment.
            if let turn = joining(), turn.replying {
                if !turn.text.isEmpty { handleDelta(turn.text) }
                handleTurnState(turn)
            }
            listenToSignals(signals)
        } catch {
            guard startGeneration == gen else { return }
            self.error = error.localizedDescription; modelNote = error.localizedDescription; active = false
        }
    }

    public func end() async {
        resetStateForStop()
        let pendingStop = stopTask
        stopTask = nil
        await pendingStop?.value
        await audio.stop()
    }

    /// Synchronously tears down call state and stops audio asynchronously (used on chat close).
    public func close() {
        error = nil
        guard active || startingGeneration != nil || signalTask != nil else { return }
        resetStateForStop()
        let audio = self.audio
        stopTask = Task { await audio.stop() }
    }

    private func resetStateForStop() {
        startGeneration &+= 1
        startingGeneration = nil; starting = false
        active = false; minimized = false; startedAt = nil
        inputLevel = 0; outputLevel = 0; speakingLine = ""; activeTool = nil; error = nil
        sending = false
        signalTask?.cancel(); signalTask = nil
        run(engine.reduce(event: .stop))
    }

    public func toggleMute() async {
        let gen = startGeneration
        muted.toggle()
        let next = muted
        await audio.setMuted(next)
        guard startGeneration == gen else { return }
        run(engine.reduce(event: .mute(muted: next)))
    }

    public func toggleSpeaker() async {
        let gen = startGeneration
        let next = !speaker
        do {
            try await audio.setSpeaker(next)
            guard startGeneration == gen else { return }
            speaker = next
        } catch {
            guard startGeneration == gen else { return }
            self.error = error.localizedDescription
        }
    }

    public func minimize() { minimized = true }
    public func reopen() { minimized = false }

    /// Feeds a streaming agent markdown delta into the Rust turn reducer for low-latency TTS.
    public func handleDelta(_ delta: String) {
        guard active else { return }
        run(engine.reduce(event: .delta(text: delta)))
    }

    /// Called when the agent's final reply item lands in the thread.
    public func handleAgentReply(_ markdown: String) {
        guard active else { return }
        activeTool = nil
        run(engine.reduce(event: .agentReply(markdown: markdown)))
        if !markdown.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            appendTranscript(fromYou: false, text: markdown)
        }
    }

    /// Pauses the streaming reply while the turn waits on an approval, and clears it once the turn is over.
    public func handleTurnState(_ turn: TurnState) {
        guard active else { return }
        guard !turn.replying else {
            run(engine.reduce(event: .turnBlocked(blocked: !turn.working)))
            return
        }
        activeTool = nil
        run(engine.reduce(event: .turnIdle))
    }

    public func handleToolActivity(_ label: String?) {
        guard active else { return }
        activeTool = label
    }

    private func loadCatalog(service: ChatService?, generation: UInt64) async -> TurnsConfig {
        let fallbackTurns = defaultTurns(pauseMs: nil)
        guard let service, let loaded = try? await service.speechCatalog() else {
            guard startGeneration == generation else { return fallbackTurns }
            catalog = nil
            readyModelFolder = nil
            voiceEngine = .system
            voiceId = nil
            engine = TurnEngineHandle(waitMs: defaultWaitMs)
            run(engine.reduce(event: .ready(ready: false)))
            return fallbackTurns
        }
        guard startGeneration == generation else { return fallbackTurns }
        let reconciled = await store.reconcile(with: loaded)
        guard startGeneration == generation else { return fallbackTurns }
        let modelName = reconciled.pick.name ?? loaded.defaultModel
        let variant = loaded.models.first(where: { $0.name == modelName })
        let folder: URL?
        if let variant {
            folder = await store.readyFolder(for: variant)
            guard startGeneration == generation else { return fallbackTurns }
        } else {
            folder = nil
        }

        catalog = loaded
        let turns = defaultTurns(pauseMs: loaded.pauseMs)
        engine = TurnEngineHandle(waitMs: turnsWaitMs(turns: turns))
        readyModelFolder = folder
        run(engine.reduce(event: .ready(ready: folder != nil)))
        modelNote = folder != nil ? reconciled.notice : (loaded.broken ?? reconciled.notice)
        if folder == nil, let variant, service.serverURL != nil || store.hasCustomDownloader {
            ensureModelReady(variant: variant, generation: generation)
        }
        if let voiceName = loaded.defaultVoice,
            let ttsVoice = loaded.voices.first(where: { $0.id == voiceName })
        {
            voiceEngine = ttsVoice.engine
            voiceId = ttsVoice.engine == .kokoro ? KokoroSynthesizer.normalizeVoice(ttsVoice.id) : ttsVoice.id
        } else {
            voiceEngine = .system
            voiceId = nil
        }
        return turns
    }

    public static func preferredLanguages() -> [String] {
        Locale.preferredLanguages.compactMap { Locale(identifier: $0).language.languageCode?.identifier }
    }
}
