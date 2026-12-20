// Composer voice note state machine (`@Observable`): hold-to-record, slide-left cancel, slide-up
// lock (driven by Rust `voiceNoteSlide` & `voiceNoteClock`), stop-to-draft, and bubble playback.
import CooeeFFI
import Foundation
import Observation

/// Recording phase for the composer's voice note gesture.
public enum VoiceNotePhase: Equatable, Sendable {
    case idle
    case holding
    case locked
    case transcribing
}

/// Manages composer voice note capture, gestures, and chat-bubble playback.
@MainActor @Observable
public final class VoiceNoteModel {
    public private(set) var phase: VoiceNotePhase = .idle
    public private(set) var tenths: UInt32 = 0
    public private(set) var level: Float = 0
    public private(set) var bars: [Float] = []
    public private(set) var dragOffset: CGSize = .zero
    public var error: String?

    public internal(set) var playingFile: String?
    public internal(set) var pausedFile: String?
    public internal(set) var playbackProgress: Double = 0

    @ObservationIgnored internal let service: VoiceNoteService
    @ObservationIgnored private let locale: Locale
    @ObservationIgnored internal var canStartCapture: (@MainActor () -> Bool)?
    @ObservationIgnored private var clockTask: Task<Void, Never>?
    @ObservationIgnored internal var audioCache: [String: Data] = [:]
    @ObservationIgnored private var holdGeneration: UInt64 = 0
    @ObservationIgnored internal var playbackGeneration: UInt64 = 0
    @ObservationIgnored private var recorderStarted = false
    @ObservationIgnored private var holdGestureActive = false

    public init(service: VoiceNoteService = LiveVoiceNoteRecorder(), locale: Locale = .current) {
        self.service = service
        self.locale = locale
    }

    public var isRecording: Bool { phase == .holding || phase == .locked }
    public var isCapturing: Bool { phase != .idle }
    public var clockText: String { voiceNoteClock(tenths: tenths) }

    /// Starts holding to record a voice note.
    public func beginHold() async {
        guard phase == .idle, canStartCapture?() ?? true else { return }
        await runStartRecording(generation: enterHoldingState())
    }

    /// Latched drag update from the composer mic gesture: starts once per gesture, updates slide state while holding,
    /// and ignores further movements after slide-to-cancel until the drag ends.
    public func handleHoldDragChanged(_ translation: CGSize) {
        if !holdGestureActive {
            holdGestureActive = true
            if phase == .idle { startHoldGesture() }
        } else if phase == .holding {
            updateHoldGesture(translation)
        }
    }

    /// Ends the latched composer mic drag gesture, sending only if recording is still `.holding`.
    public func handleHoldDragEnded(send: @escaping (String, VoiceNoteAudio) async -> Void) {
        holdGestureActive = false
        if phase == .holding { endHoldGesture(send: send) }
    }

    /// Unlatches the composer mic drag gesture when interrupted/cancelled by the system.
    public func handleHoldDragCancelled() {
        holdGestureActive = false
        if phase == .holding { cancelHoldGesture() }
    }

    /// Synchronous gesture entry: transitions immediately to `.holding` before starting audio.
    public func startHoldGesture() {
        guard phase == .idle, canStartCapture?() ?? true else { return }
        let gen = enterHoldingState()
        Task { [weak self] in await self?.runStartRecording(generation: gen) }
    }

    /// Synchronous drag update while holding; delegates slide thresholds to Rust `voiceNoteSlide`.
    public func updateHoldGesture(_ translation: CGSize) {
        guard phase == .holding else { return }
        dragOffset = translation
        switch voiceNoteSlide(dx: Float(translation.width), dy: Float(translation.height)) {
        case .cancel: cancelHoldGesture()
        case .lock: phase = .locked; dragOffset = .zero
        case .none: break
        }
    }

    /// Synchronous release entry: cancels quick tap before recording starts, else transcribes and delivers.
    public func endHoldGesture(send: @escaping (String, VoiceNoteAudio) async -> Void) {
        guard phase == .holding else { return }
        guard recorderStarted else { cancelHoldGesture(); return }
        let gen = beginFinishing()
        Task { [weak self] in await self?.completeDelivery(generation: gen, deliver: send) }
    }

    /// Synchronous cancel entry (used for slide-cancel and system gesture cancellation).
    public func cancelHoldGesture() {
        guard phase == .holding || phase == .locked else { return }
        resetHoldState()
        let service = self.service
        Task { await service.cancelRecording() }
    }

    /// Processes a drag translation while holding; delegates slide thresholds to Rust `voiceNoteSlide`.
    public func updateDrag(_ translation: CGSize) async {
        guard phase == .holding else { return }
        dragOffset = translation
        switch voiceNoteSlide(dx: Float(translation.width), dy: Float(translation.height)) {
        case .cancel: await cancel()
        case .lock: phase = .locked; dragOffset = .zero
        case .none: break
        }
    }

    /// Completes a hold-to-record gesture by transcribing and sending immediately.
    public func releaseHold(send: (String, VoiceNoteAudio) async -> Void) async {
        guard phase == .holding else { return }
        guard recorderStarted else { await cancel(); return }
        await finishAndDeliver(send)
    }

    /// Cancels an active recording (from either holding or locked state).
    public func cancel() async {
        resetHoldState()
        await service.cancelRecording()
    }

    /// Synchronously cancels any active recording or playback and tears down audio asynchronously (used on chat close).
    public func close() {
        let wasRecording = phase != .idle
        let wasPlaying = playingFile != nil || pausedFile != nil
        holdGestureActive = false; error = nil
        resetHoldState()
        playbackGeneration &+= 1; playingFile = nil; pausedFile = nil; playbackProgress = 0
        guard wasRecording || wasPlaying else { return }
        let service = self.service
        Task {
            if wasRecording { await service.cancelRecording() }
            if wasPlaying { await service.stopPlayback() }
        }
    }

    /// Stops a locked recording, transcribes it, and hands audio + transcript to the composer draft.
    public func stopToDraft(attach: (String, VoiceNoteAudio) -> Void) async {
        guard phase == .locked else { return }
        guard recorderStarted else { await cancel(); return }
        await finishAndDeliver { transcript, audio in attach(transcript, audio) }
    }

    /// Stops a locked recording, transcribes it, and sends immediately.
    public func sendLocked(send: (String, VoiceNoteAudio) async -> Void) async {
        guard phase == .locked else { return }
        guard recorderStarted else { await cancel(); return }
        await finishAndDeliver(send)
    }

    private func enterHoldingState() -> UInt64 {
        holdGeneration &+= 1
        recorderStarted = false; error = nil
        tenths = 0; level = 0; bars = []; dragOffset = .zero
        playbackGeneration &+= 1
        playingFile = nil; pausedFile = nil; playbackProgress = 0
        phase = .holding
        return holdGeneration
    }

    private func resetHoldState() {
        holdGeneration &+= 1
        recorderStarted = false
        stopClock()
        phase = .idle; tenths = 0; level = 0; bars = []; dragOffset = .zero
    }

    private func runStartRecording(generation gen: UInt64) async {
        guard holdGeneration == gen, isRecording else { return }
        do {
            try await service.startRecording { [weak self] lvl in
                Task { @MainActor [weak self] in
                    self?.recordLevel(lvl, generation: gen)
                }
            }
            guard holdGeneration == gen, isRecording else {
                if phase == .idle { await service.cancelRecording() }
                return
            }
            recorderStarted = true
            startClock()
        } catch {
            guard holdGeneration == gen else { return }
            phase = .idle; recorderStarted = false
            self.error = error.localizedDescription
        }
    }

    private func finishAndDeliver(_ deliver: (String, VoiceNoteAudio) async -> Void) async {
        let gen = beginFinishing()
        await completeDelivery(generation: gen, deliver: deliver)
    }

    private func beginFinishing() -> UInt64 {
        holdGeneration &+= 1
        recorderStarted = false
        stopClock()
        phase = .transcribing
        dragOffset = .zero
        return holdGeneration
    }

    private func completeDelivery(generation gen: UInt64, deliver: (String, VoiceNoteAudio) async -> Void) async {
        do {
            let audio = try await service.stopRecording()
            guard holdGeneration == gen else { return }
            audioCache[audio.filename] = audio.data
            let transcript = (try? await service.transcribe(m4aData: audio.data, locale: locale)) ?? ""
            guard holdGeneration == gen else { return }
            phase = .idle
            tenths = 0
            level = 0
            bars = []
            await deliver(transcript.trimmingCharacters(in: .whitespacesAndNewlines), audio)
        } catch {
            guard holdGeneration == gen else { return }
            phase = .idle
            tenths = 0
            level = 0
            bars = []
            self.error = error.localizedDescription
        }
    }

    private func recordLevel(_ value: Float, generation: UInt64) {
        guard holdGeneration == generation, isRecording else { return }
        level = value
        bars.append(max(0.08, min(1, value)))
        if bars.count > 28 { bars.removeFirst(bars.count - 28) }
    }

    private func startClock() {
        stopClock()
        clockTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(100))
                guard !Task.isCancelled, let self, self.isRecording else { break }
                self.tenths &+= 1
            }
        }
    }

    private func stopClock() {
        clockTask?.cancel()
        clockTask = nil
    }
}
