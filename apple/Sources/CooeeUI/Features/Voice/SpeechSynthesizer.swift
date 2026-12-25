// Streaming TTS synthesis (Kokoro local/HTTP runtime with automatic fallback to Apple system
// `AVSpeechSynthesizer.write`) and a barge-in-capable `CallAudioPlayer` on the call's mixer.
import AVFoundation
import CooeeFFI
import Foundation

/// One chunk of synthesized mono float32 PCM audio.
public struct AudioChunk: Sendable, Equatable {
    public let samples: [Float]
    public let sampleRate: Double

    public init(samples: [Float], sampleRate: Double) {
        self.samples = samples
        self.sampleRate = sampleRate
    }
}

/// Streams PCM audio chunks for a cleaned `SpokenLine`.
public protocol SpeechSynthesizer: Sendable {
    func synthesize(_ line: SpokenLine) -> AsyncThrowingStream<AudioChunk, Error>
}

/// Pluggable Kokoro synthesis runtime (e.g. local CoreML/MLX Kokoro or loopback server).
public protocol KokoroRuntime: Sendable {
    func synthesize(text: String, voice: String, language: String) -> AsyncThrowingStream<AudioChunk, Error>
}

/// Streams PCM buffers from Apple's `AVSpeechSynthesizer.write(_:toBufferCallback:)`.
public struct SystemVoiceSynthesizer: SpeechSynthesizer {
    public init() {}

    public func synthesize(_ line: SpokenLine) -> AsyncThrowingStream<AudioChunk, Error> {
        AsyncThrowingStream { continuation in
            let text = line.text.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !text.isEmpty else {
                continuation.finish()
                return
            }
            let synth = AVSpeechSynthesizer()
            let utterance = AVSpeechUtterance(string: text)
            utterance.voice = Self.voice(for: line.language)
            utterance.rate = AVSpeechUtteranceDefaultSpeechRate

            let box = UncheckedSynthBox(synth: synth)
            continuation.onTermination = { _ in
                box.stop()
            }
            synth.write(utterance) { buffer in
                guard let pcm = buffer as? AVAudioPCMBuffer else { return }
                if pcm.frameLength == 0 {
                    continuation.finish()
                    return
                }
                let samples = Self.extractMonoFloat(pcm)
                if !samples.isEmpty {
                    continuation.yield(AudioChunk(samples: samples, sampleRate: pcm.format.sampleRate))
                }
            }
        }
    }

    private static func voice(for language: String) -> AVSpeechSynthesisVoice? {
        if language == "th" {
            return AVSpeechSynthesisVoice(language: "th-TH")
        }
        return AVSpeechSynthesisVoice(language: language)
            ?? AVSpeechSynthesisVoice(language: "en-US")
    }

    internal static func extractMonoFloat(_ buffer: AVAudioPCMBuffer) -> [Float] {
        let count = Int(buffer.frameLength)
        guard count > 0 else { return [] }
        if let floatData = buffer.floatChannelData?[0] {
            return Array(UnsafeBufferPointer(start: floatData, count: count))
        }
        if let int16Data = buffer.int16ChannelData?[0] {
            let scale: Float = 1.0 / Float(Int16.max)
            return (0..<count).map { Float(int16Data[$0]) * scale }
        }
        if let int32Data = buffer.int32ChannelData?[0] {
            let scale: Float = 1.0 / Float(Int32.max)
            return (0..<count).map { Float(int32Data[$0]) * scale }
        }
        return []
    }
}

private final class UncheckedSynthBox: @unchecked Sendable {
    private let synth: AVSpeechSynthesizer
    init(synth: AVSpeechSynthesizer) { self.synth = synth }
    func stop() { synth.stopSpeaking(at: .immediate) }
}

/// Loopback Kokoro TTS runtime backed by Rust `KokoroClient` (`reqwest` + Int16 PCM decode in Rust).
public struct RustKokoroRuntime: KokoroRuntime {
    private let client: KokoroClient

    public init(client: KokoroClient) {
        self.client = client
    }

    public init(endpoint: URL) throws {
        self.client = try KokoroClient(endpoint: endpoint.absoluteString)
    }

    public static func fromEnvironment() -> RustKokoroRuntime? {
        kokoroClientFromEnv().map(RustKokoroRuntime.init(client:))
    }

    public func synthesize(text: String, voice: String, language: String) -> AsyncThrowingStream<AudioChunk, Error> {
        let client = self.client
        return AsyncThrowingStream { continuation in
            let listener = PcmBridge { samples, sampleRate in
                continuation.yield(AudioChunk(samples: samples, sampleRate: Double(sampleRate)))
            }
            let task = Task {
                do {
                    try await client.synthesize(
                        text: text, voice: voice, language: language, listener: listener)
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}

private final class PcmBridge: PcmChunkListener, Sendable {
    private let yieldChunk: @Sendable ([Float], UInt32) -> Void

    init(yieldChunk: @escaping @Sendable ([Float], UInt32) -> Void) {
        self.yieldChunk = yieldChunk
    }

    func onChunk(samples: [Float], sampleRate: UInt32) {
        yieldChunk(samples, sampleRate)
    }
}

/// Routes Kokoro lines through `KokoroRuntime` when available, falling back seamlessly to
/// `SystemVoiceSynthesizer` for Thai or when Kokoro isn't configured.
public struct KokoroSynthesizer: SpeechSynthesizer {
    private let kokoro: KokoroRuntime?
    private let fallback: SpeechSynthesizer

    public init(
        kokoro: KokoroRuntime? = RustKokoroRuntime.fromEnvironment(),
        fallback: SpeechSynthesizer = SystemVoiceSynthesizer()
    ) {
        self.kokoro = kokoro
        self.fallback = fallback
    }

    /// Normalizes a catalog voice id (e.g. `kokoro-af_heart`) to the voice name expected by Kokoro (`af_heart`).
    public static func normalizeVoice(_ raw: String?) -> String {
        guard let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
            return "af_heart"
        }
        let stripped = trimmed.hasPrefix("kokoro-") ? String(trimmed.dropFirst("kokoro-".count)) : trimmed
        return stripped.isEmpty ? "af_heart" : stripped
    }

    public func synthesize(_ line: SpokenLine) -> AsyncThrowingStream<AudioChunk, Error> {
        guard line.engine == .kokoro, line.language != "th", let kokoro else {
            return fallback.synthesize(line)
        }
        let voice = Self.normalizeVoice(line.voice)
        let primary = kokoro.synthesize(text: line.text, voice: voice, language: line.language)
        return AsyncThrowingStream { continuation in
            let task = Task {
                var emitted = false
                do {
                    for try await chunk in primary {
                        emitted = true
                        continuation.yield(chunk)
                    }
                    continuation.finish()
                } catch {
                    if emitted || Task.isCancelled {
                        continuation.finish()
                        return
                    }
                    do {
                        for try await chunk in fallback.synthesize(line) {
                            continuation.yield(chunk)
                        }
                        continuation.finish()
                    } catch {
                        continuation.finish(throwing: error)
                    }
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}

/// Schedules streaming TTS PCM chunks onto the call engine's `AVAudioPlayerNode` (sharing the
/// voice-processed mixer for hardware AEC) with instant barge-in `hush()`.
public final class CallAudioPlayer: @unchecked Sendable {
    public let node = AVAudioPlayerNode()
    private let lock = NSLock()
    private var attachedFormat: AVAudioFormat?
    private var pendingBuffers: Int = 0
    private var drainWaiters: [CheckedContinuation<Void, Never>] = []
    private var generation: UInt64 = 0
    private let onLevel: @Sendable (Float) -> Void

    public init(onLevel: @escaping @Sendable (Float) -> Void = { _ in }) {
        self.onLevel = onLevel
    }

    /// Attaches and connects the player node to `engine`'s main mixer at `sampleRate`.
    public func attach(to engine: AVAudioEngine, sampleRate: Double = 24_000) {
        lock.lock()
        defer { lock.unlock() }
        guard let fmt = AVAudioFormat(
            commonFormat: .pcmFormatFloat32, sampleRate: sampleRate, channels: 1, interleaved: false)
        else { return }
        if node.engine == nil {
            engine.attach(node)
        }
        engine.connect(node, to: engine.mainMixerNode, format: fmt)
        attachedFormat = fmt
    }

    /// Schedules a PCM chunk for playback, resampling to the attached player format if needed.
    public func schedule(_ chunk: AudioChunk) {
        guard !chunk.samples.isEmpty else { return }
        let (fmt, gen): (AVAudioFormat?, UInt64) = lock.withLock { (attachedFormat, generation) }
        guard let fmt else { return }
        let samples = Self.resampleLinear(chunk.samples, from: chunk.sampleRate, to: fmt.sampleRate)
        guard !samples.isEmpty,
            let buffer = AVAudioPCMBuffer(pcmFormat: fmt, frameCapacity: AVAudioFrameCount(samples.count))
        else { return }
        buffer.frameLength = AVAudioFrameCount(samples.count)
        if let dst = buffer.floatChannelData?[0] {
            samples.withUnsafeBufferPointer { src in
                if let base = src.baseAddress { dst.update(from: base, count: samples.count) }
            }
        }
        onLevel(AudioResampler.rms(of: samples))
        lock.withLock { pendingBuffers += 1 }
        node.scheduleBuffer(buffer) { [weak self] in
            self?.bufferCompleted(generation: gen)
        }
        // A node of a stopped engine can't play; `hush()` clears what waits when the engine is built again.
        if !node.isPlaying, node.engine?.isRunning == true { node.play() }
    }

    /// Immediately silences playback for barge-in (< 20 ms).
    public func hush() {
        let waiters: [CheckedContinuation<Void, Never>] = lock.withLock {
            generation &+= 1
            pendingBuffers = 0
            let list = drainWaiters
            drainWaiters.removeAll()
            return list
        }
        node.stop()
        node.reset()
        onLevel(0)
        for w in waiters { w.resume() }
    }

    /// Waits until all scheduled buffers finish playing or `hush()` is called.
    public func waitUntilDrained() async {
        await withCheckedContinuation { continuation in
            let done: Bool = lock.withLock {
                if pendingBuffers <= 0 { return true }
                drainWaiters.append(continuation)
                return false
            }
            if done { continuation.resume() }
        }
    }

    private func bufferCompleted(generation gen: UInt64) {
        let waiters: [CheckedContinuation<Void, Never>] = lock.withLock {
            guard generation == gen else { return [] }
            pendingBuffers = max(0, pendingBuffers - 1)
            guard pendingBuffers == 0 else { return [] }
            let list = drainWaiters
            drainWaiters.removeAll()
            return list
        }
        if !waiters.isEmpty {
            onLevel(0)
            for w in waiters { w.resume() }
        }
    }

    private static func resampleLinear(_ samples: [Float], from srcRate: Double, to dstRate: Double) -> [Float] {
        guard srcRate > 0, dstRate > 0, abs(srcRate - dstRate) > 1 else { return samples }
        let ratio = srcRate / dstRate
        let outCount = max(1, Int(Double(samples.count) / ratio))
        var out = [Float](repeating: 0, count: outCount)
        let last = samples.count - 1
        for i in 0..<outCount {
            let pos = Double(i) * ratio
            let idx = min(Int(pos), last)
            let next = min(idx + 1, last)
            let frac = Float(pos - Double(idx))
            out[i] = samples[idx] * (1 - frac) + samples[next] * frac
        }
        return out
    }
}
