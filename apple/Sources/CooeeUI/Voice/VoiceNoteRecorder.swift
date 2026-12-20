// Composer voice note audio capture (`.m4a`), on-device transcription, and `.m4a` playback.
import AVFoundation
import CooeeFFI
import Foundation

/// Captured voice note audio ready to upload or send.
public struct VoiceNoteAudio: Sendable, Equatable {
    public let data: Data
    public let seconds: UInt32
    public let filename: String

    public init(data: Data, seconds: UInt32, filename: String? = nil) {
        self.data = data
        self.seconds = max(1, seconds)
        self.filename = filename ?? voiceNoteFilename(seconds: self.seconds)
    }
}

/// Abstract audio I/O for composer voice notes (mockable in tests).
public protocol VoiceNoteService: Sendable {
    func startRecording(onLevel: @escaping @Sendable (Float) -> Void) async throws
    func stopRecording() async throws -> VoiceNoteAudio
    func cancelRecording() async
    func transcribe(m4aData: Data, locale: Locale) async throws -> String
    func play(data: Data, onProgress: @escaping @Sendable (Double, Bool) -> Void) async throws
    func pausePlayback() async
    func resumePlayback(onProgress: @escaping @Sendable (Double, Bool) -> Void) async throws -> Bool
    func stopPlayback() async
}

extension VoiceNoteService {
    public func pausePlayback() async { await stopPlayback() }
    public func resumePlayback(onProgress: @escaping @Sendable (Double, Bool) -> Void) async throws -> Bool { false }
}

/// Live `AVAudioRecorder` + `AVAudioPlayer` + `SpeechTranscriber` implementation for voice notes.
public actor LiveVoiceNoteRecorder: VoiceNoteService {
    private let session: AudioSessionController
    private let transcriber: SpeechTranscriber?
    private let store: SpeechModelStore
    private let whisperRuntime: WhisperRuntime
    private let requestMicPermission: @Sendable () async -> Bool

    private var recorder: AVAudioRecorder?
    private var recordingURL: URL?
    private var startedAt: Date?
    private var meterTask: Task<Void, Never>?
    private var recordingToken: UInt64 = 0
    private var wantRecording = false

    private var player: AVAudioPlayer?
    private var playbackTask: Task<Void, Never>?
    private var playbackToken: UInt64 = 0

    public init(
        session: AudioSessionController = .shared,
        transcriber: SpeechTranscriber? = nil,
        store: SpeechModelStore = .shared,
        whisperRuntime: WhisperRuntime? = nil,
        requestMicPermission: (@Sendable () async -> Bool)? = nil
    ) {
        self.session = session
        self.transcriber = transcriber
        self.store = store
        self.whisperRuntime = whisperRuntime ?? LiveWhisperKitRuntime(
            tokenizerFolder: store.root.appendingPathComponent("tokenizers", isDirectory: true))
        self.requestMicPermission = requestMicPermission ?? { await AudioSessionController.requestMicrophonePermission() }
    }

    public func startRecording(onLevel: @escaping @Sendable (Float) -> Void) async throws {
        recordingToken &+= 1
        let token = recordingToken
        wantRecording = true
        await stopPlayback()
        guard recordingToken == token else { return }
        tearDownRecorder()
        let permitted = await requestMicPermission()
        guard recordingToken == token else { return }
        guard permitted else {
            wantRecording = false
            throw TranscribeError.microphoneUnauthorized
        }
        do {
            try await session.configureForRecording(owner: .recording)
        } catch {
            if recordingToken == token { wantRecording = false }
            throw error
        }
        guard recordingToken == token else {
            if !wantRecording && recorder == nil {
                await session.deactivate(owner: .recording)
            }
            return
        }

        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("cooee-note-\(UUID().uuidString).m4a")
        let settings: [String: Any] = [
            AVFormatIDKey: Int(kAudioFormatMPEG4AAC),
            AVSampleRateKey: 16_000,
            AVNumberOfChannelsKey: 1,
            AVEncoderAudioQualityKey: AVAudioQuality.medium.rawValue,
        ]
        let rec: AVAudioRecorder
        do {
            rec = try AVAudioRecorder(url: url, settings: settings)
        } catch {
            wantRecording = false
            await session.deactivate(owner: .recording)
            throw error
        }
        rec.isMeteringEnabled = true
        guard rec.record() else {
            wantRecording = false
            await session.deactivate(owner: .recording)
            throw TranscribeError.failed("Unable to start voice recording")
        }
        recorder = rec
        recordingURL = url
        startedAt = .now

        meterTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(50))
                guard !Task.isCancelled, let level = await self?.currentMeterLevel() else { break }
                onLevel(level)
            }
        }
    }

    public func stopRecording() async throws -> VoiceNoteAudio {
        recordingToken &+= 1
        wantRecording = false
        meterTask?.cancel()
        meterTask = nil
        guard let rec = recorder, let url = recordingURL else {
            await session.deactivate(owner: .recording)
            throw TranscribeError.emptyAudio
        }
        let duration = max(1, UInt32(round(max(rec.currentTime, Date.now.timeIntervalSince(startedAt ?? .now)))))
        rec.stop()
        recorder = nil
        recordingURL = nil
        startedAt = nil
        await session.deactivate(owner: .recording)

        defer { try? FileManager.default.removeItem(at: url) }
        let data = try Data(contentsOf: url)
        return VoiceNoteAudio(data: data, seconds: duration)
    }

    public func cancelRecording() async {
        recordingToken &+= 1
        wantRecording = false
        tearDownRecorder()
        await session.deactivate(owner: .recording)
    }

    private func tearDownRecorder() {
        meterTask?.cancel()
        meterTask = nil
        recorder?.stop()
        recorder = nil
        if let url = recordingURL {
            try? FileManager.default.removeItem(at: url)
        }
        recordingURL = nil
        startedAt = nil
    }

    public func transcribe(m4aData: Data, locale: Locale) async throws -> String {
        guard !m4aData.isEmpty else { return "" }
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("cooee-note-stt-\(UUID().uuidString).m4a")
        try m4aData.write(to: url, options: .atomic)
        defer { try? FileManager.default.removeItem(at: url) }

        let samples = try Self.decodeTo16kMono(url: url)
        if let transcriber {
            return try await transcriber.transcribe(samples16k: samples, locale: locale)
        }
        let folder: URL?
        if let kept = await store.currentPick().kept {
            folder = await store.readyFolder(for: kept)
        } else {
            folder = nil
        }
        let live = WhisperKitTranscriber(runtime: whisperRuntime, modelFolder: folder)
        return try await live.transcribe(samples16k: samples, locale: locale)
    }

    public func play(data: Data, onProgress: @escaping @Sendable (Double, Bool) -> Void) async throws {
        playbackToken &+= 1
        let token = playbackToken
        await stopPlaybackInternal()
        guard playbackToken == token else { return }
        try await session.configureForPlayback(owner: .playback)
        guard playbackToken == token else {
            if !(player?.isPlaying ?? false) { await session.deactivate(owner: .playback) }
            return
        }
        let audioPlayer: AVAudioPlayer
        do {
            audioPlayer = try AVAudioPlayer(data: data)
        } catch {
            await session.deactivate(owner: .playback)
            throw error
        }
        audioPlayer.prepareToPlay()
        guard audioPlayer.play() else {
            await session.deactivate(owner: .playback)
            throw TranscribeError.failed("Unable to play voice note")
        }
        player = audioPlayer
        onProgress(0, true)
        startPlaybackLoop(token: token, onProgress: onProgress)
    }

    public func pausePlayback() async {
        playbackToken &+= 1
        playbackTask?.cancel()
        playbackTask = nil
        player?.pause()
        await session.deactivate(owner: .playback)
    }

    public func resumePlayback(onProgress: @escaping @Sendable (Double, Bool) -> Void) async throws -> Bool {
        guard let audioPlayer = player else { return false }
        playbackToken &+= 1
        let token = playbackToken
        try await session.configureForPlayback(owner: .playback)
        guard playbackToken == token, player === audioPlayer else {
            if !(player?.isPlaying ?? false) { await session.deactivate(owner: .playback) }
            return false
        }
        guard audioPlayer.play() else {
            await session.deactivate(owner: .playback)
            throw TranscribeError.failed("Unable to resume voice note")
        }
        let dur = max(audioPlayer.duration, 0.01)
        onProgress(min(1, max(0, audioPlayer.currentTime / dur)), true)
        startPlaybackLoop(token: token, onProgress: onProgress)
        return true
    }

    public func stopPlayback() async {
        playbackToken &+= 1
        await stopPlaybackInternal()
    }

    private func stopPlaybackInternal() async {
        playbackTask?.cancel()
        playbackTask = nil
        player?.stop()
        player = nil
        await session.deactivate(owner: .playback)
    }

    private func startPlaybackLoop(token: UInt64, onProgress: @escaping @Sendable (Double, Bool) -> Void) {
        playbackTask?.cancel()
        playbackTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(100))
                guard !Task.isCancelled, let state = await self?.playbackState(token: token) else { break }
                onProgress(state.progress, state.playing)
                if !state.playing {
                    await self?.finishPlayback(token: token)
                    break
                }
            }
        }
    }

    private func currentMeterLevel() -> Float? {
        guard let recorder, recorder.isRecording else { return nil }
        recorder.updateMeters()
        let power = recorder.averagePower(forChannel: 0)
        return max(0, min(1, (power + 50) / 50))
    }

    private func playbackState(token: UInt64) -> (progress: Double, playing: Bool)? {
        guard playbackToken == token, let player else { return nil }
        let dur = max(player.duration, 0.01)
        let progress = min(1, max(0, player.currentTime / dur))
        return (progress, player.isPlaying)
    }

    private func finishPlayback(token: UInt64) async {
        guard playbackToken == token else { return }
        playbackTask = nil
        player = nil
        await session.deactivate(owner: .playback)
    }

    private static func decodeTo16kMono(url: URL) throws -> [Float] {
        let file = try AVAudioFile(forReading: url)
        let format = file.processingFormat
        let frameCount = AVAudioFrameCount(file.length)
        guard frameCount > 0,
            let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frameCount)
        else { return [] }
        try file.read(into: buffer)
        let resampler = AudioResampler()
        return resampler.convert(buffer).samples
    }
}
