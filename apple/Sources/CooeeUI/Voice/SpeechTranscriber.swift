// Strictly on-device speech transcription: live WhisperKit CoreML inference when a downloaded model
// is ready, with strictly on-device Apple Speech fallback (audio never leaves the device).
import AVFoundation
import CooeeFFI
import Foundation
import Speech
@preconcurrency import WhisperKit

/// Transcribes 16 kHz mono float32 PCM samples into text, optionally biased by owner/persona name hints.
public protocol SpeechTranscriber: Sendable {
    func transcribe(samples16k: [Float], locale: Locale, hints: [String]) async throws -> String
}

extension SpeechTranscriber {
    public func transcribe(samples16k: [Float], locale: Locale) async throws -> String {
        try await transcribe(samples16k: samples16k, locale: locale, hints: [])
    }
}

/// Pluggable local WhisperKit inference backend.
public protocol WhisperRuntime: Sendable {
    func transcribe(samples16k: [Float], modelFolder: URL, language: String?, hints: [String]) async throws -> String
}

/// Errors raised while transcribing voice audio.
public enum TranscribeError: Error, LocalizedError, Sendable, Equatable {
    case microphoneUnauthorized
    case microphoneUnavailable
    case unauthorized
    case recognizerUnavailable
    case emptyAudio
    case failed(String)

    public var errorDescription: String? {
        switch self {
        case .microphoneUnauthorized: "cooee can't use the microphone; allow it in Settings."
        case .microphoneUnavailable: "No microphone input is available."
        case .unauthorized: "Speech recognition permission is required."
        case .recognizerUnavailable: "On-device speech recognizer is unavailable."
        case .emptyAudio: "No speech audio captured."
        case .failed(let reason): reason
        }
    }
}

/// Strictly on-device Apple Speech transcriber (`SFSpeechRecognizer` with `requiresOnDeviceRecognition = true`).
public struct AppleSpeechTranscriber: SpeechTranscriber {
    private let requestAuth: @Sendable () async -> Bool
    private let recognizerProvider: @Sendable (Locale) -> SFSpeechRecognizer?

    public init() {
        self.requestAuth = { await Self.requestAuthorization() }
        self.recognizerProvider = { Self.onDeviceRecognizer(for: $0) }
    }

    internal init(
        requestAuth: @escaping @Sendable () async -> Bool,
        recognizerProvider: @escaping @Sendable (Locale) -> SFSpeechRecognizer?
    ) {
        self.requestAuth = requestAuth
        self.recognizerProvider = recognizerProvider
    }

    public func transcribe(samples16k: [Float], locale: Locale, hints: [String] = []) async throws -> String {
        guard samples16k.count >= 1_600 else { return "" }
        let authorized = await requestAuth()
        guard authorized else { throw TranscribeError.unauthorized }
        guard let recognizer = recognizerProvider(locale),
            recognizer.isAvailable,
            recognizer.supportsOnDeviceRecognition
        else {
            throw TranscribeError.recognizerUnavailable
        }

        let tempURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("cooee-stt-\(UUID().uuidString).wav")
        defer { try? FileManager.default.removeItem(at: tempURL) }
        try Self.writeWav(samples16k: samples16k, to: tempURL)

        let request = SFSpeechURLRecognitionRequest(url: tempURL)
        request.shouldReportPartialResults = false
        request.requiresOnDeviceRecognition = true
        if !hints.isEmpty {
            request.contextualStrings = hints
        }
        return try await Self.recognize(recognizer: recognizer, request: request)
    }

    /// Returns an available `SFSpeechRecognizer` that guarantees on-device recognition, or `nil`.
    internal static func onDeviceRecognizer(for locale: Locale) -> SFSpeechRecognizer? {
        let candidates = [SFSpeechRecognizer(locale: locale), SFSpeechRecognizer()].compactMap { $0 }
        return candidates.first { $0.isAvailable && $0.supportsOnDeviceRecognition }
    }

    internal static func requestAuthorization() async -> Bool {
        let current = SFSpeechRecognizer.authorizationStatus()
        if current == .authorized { return true }
        if current == .denied || current == .restricted { return false }
        return await withCheckedContinuation { continuation in
            SFSpeechRecognizer.requestAuthorization { status in
                continuation.resume(returning: status == .authorized)
            }
        }
    }

    internal static func isNoSpeech(_ error: Error) -> Bool {
        let ns = error as NSError
        if ns.domain == "kAFAssistantErrorDomain", ns.code == 1110 { return true }
        return ns.localizedDescription.localizedCaseInsensitiveContains("no speech")
    }

    private static func recognize(
        recognizer: SFSpeechRecognizer, request: SFSpeechURLRecognitionRequest
    ) async throws -> String {
        try await withCheckedThrowingContinuation { continuation in
            let lock = NSLock()
            var finished = false
            recognizer.recognitionTask(with: request) { result, error in
                lock.lock()
                defer { lock.unlock() }
                guard !finished else { return }
                if let error {
                    finished = true
                    if Self.isNoSpeech(error) {
                        continuation.resume(returning: "")
                    } else {
                        continuation.resume(throwing: TranscribeError.failed(error.localizedDescription))
                    }
                    return
                }
                if let result, result.isFinal {
                    finished = true
                    continuation.resume(returning: result.bestTranscription.formattedString)
                }
            }
        }
    }

    internal static func writeWav(samples16k: [Float], to url: URL) throws {
        guard
            let format = AVAudioFormat(
                commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false),
            let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(samples16k.count))
        else {
            throw TranscribeError.failed("Unable to allocate PCM buffer")
        }
        buffer.frameLength = AVAudioFrameCount(samples16k.count)
        if let dst = buffer.floatChannelData?[0] {
            samples16k.withUnsafeBufferPointer { src in
                if let base = src.baseAddress { dst.update(from: base, count: samples16k.count) }
            }
        }
        let file = try AVAudioFile(forWriting: url, settings: format.settings)
        try file.write(from: buffer)
    }
}

/// Live CoreML `WhisperKit` runtime linked directly via `argmax-oss-swift`, restricted to local-only
/// models and Rust-provisioned tokenizers (never downloads from Swift).
public actor LiveWhisperKitRuntime: WhisperRuntime {
    private let tokenizerFolder: URL
    private var loadedFolder: URL?
    private var pipe: WhisperKit?

    public init(tokenizerFolder: URL = SpeechModelStore.defaultTokenizerFolder()) {
        self.tokenizerFolder = tokenizerFolder
    }

    internal func validateOfflineTokenizer(repo: String, modelFolder: URL) async throws -> URL {
        let base = OfflineWhisperKit.effectiveTokenizerBase(
            repo: repo, tokenizerFolder: tokenizerFolder, modelFolder: modelFolder)
        return try await OfflineWhisperKit.validateOfflineTokenizer(
            repo: repo, tokenizerFolder: base, modelFolder: modelFolder)
    }

    public func transcribe(
        samples16k: [Float], modelFolder: URL, language: String?, hints: [String]
    ) async throws -> String {
        if loadedFolder != modelFolder || pipe == nil {
            guard OfflineWhisperKit.hasAnyLocalTokenizer(modelFolder: modelFolder, tokenizerFolder: tokenizerFolder) else {
                throw TranscribeError.failed("Offline Whisper tokenizer not provisioned")
            }
            let config = WhisperKitConfig(
                modelFolder: modelFolder.path,
                tokenizerFolder: tokenizerFolder,
                verbose: false,
                logLevel: .none,
                prewarm: true,
                load: true,
                download: false
            )
            pipe = try await OfflineWhisperKit(config)
            loadedFolder = modelFolder
        }
        guard let pipe else { throw TranscribeError.recognizerUnavailable }
        let promptTokens: [Int]?
        if !hints.isEmpty, let tokenizer = pipe.tokenizer {
            let prompt = hints.joined(separator: ", ")
            let cutoff = tokenizer.specialTokens.specialTokenBegin
            let encoded = tokenizer.encode(text: prompt).filter { $0 < cutoff }
            promptTokens = encoded.isEmpty ? nil : encoded
        } else {
            promptTokens = nil
        }
        let options = DecodingOptions(
            language: language,
            usePrefillPrompt: true,
            detectLanguage: language == nil,
            skipSpecialTokens: true,
            withoutTimestamps: true,
            promptTokens: promptTokens
        )
        let results = try await pipe.transcribe(audioArray: samples16k, decodeOptions: options)
        return results.map(\.text).joined(separator: " ").trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

/// Uses `WhisperRuntime` with a locally fetched model folder when available, falling back cleanly
/// to strictly on-device `AppleSpeechTranscriber`.
public struct WhisperKitTranscriber: SpeechTranscriber {
    private let runtime: WhisperRuntime?
    private let modelFolder: URL?
    private let fallback: SpeechTranscriber

    public init(
        runtime: WhisperRuntime? = Self.defaultRuntime(),
        modelFolder: URL? = nil,
        fallback: SpeechTranscriber = AppleSpeechTranscriber()
    ) {
        self.runtime = runtime
        self.modelFolder = modelFolder
        self.fallback = fallback
    }

    public func transcribe(samples16k: [Float], locale: Locale, hints: [String] = []) async throws -> String {
        guard samples16k.count >= 1_600 else { return "" }
        if let runtime, let modelFolder, FileManager.default.fileExists(atPath: modelFolder.path) {
            // Leave language nil so multilingual Whisper auto-detects Thai/English instead of pinning to device locale.
            if let text = try? await runtime.transcribe(
                samples16k: samples16k, modelFolder: modelFolder, language: nil, hints: hints),
                !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            {
                return text.trimmingCharacters(in: .whitespacesAndNewlines)
            }
        }
        return try await fallback.transcribe(samples16k: samples16k, locale: locale, hints: hints)
    }

    public static func defaultRuntime() -> WhisperRuntime {
        LiveWhisperKitRuntime()
    }
}
