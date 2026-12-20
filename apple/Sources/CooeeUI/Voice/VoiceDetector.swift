// Off-main-actor speech activity detection (CoreML Silero VAD when installed, calibrated adaptive
// energy fallback otherwise) and 16 kHz mono PCM resampling.
import AVFoundation
import Foundation

#if canImport(CoreML)
    import CoreML
#endif

/// Scores a 16 kHz mono frame (`512` samples = 32 ms) with speech probability in `0...1`.
public protocol SpeechDetector: Sendable {
    func reset() async
    func score(frame16k: [Float]) async -> Float
}

/// Adaptive noise-floor + voice-band energy detector used when a CoreML Silero model isn't bundled.
public actor AdaptiveEnergyDetector: SpeechDetector {
    private var noiseFloor: Float = 0.008
    private var warmedFrames: Int = 0

    public init() {}

    public func reset() async {
        noiseFloor = 0.008
        warmedFrames = 0
    }

    public func score(frame16k: [Float]) async -> Float {
        guard !frame16k.isEmpty else { return 0 }
        var sumSq: Float = 0
        var crossings: Int = 0
        var prev = frame16k[0]
        for s in frame16k {
            sumSq += s * s
            if (prev >= 0 && s < 0) || (prev < 0 && s >= 0) { crossings += 1 }
            prev = s
        }
        let rms = sqrt(sumSq / Float(frame16k.count))
        let zcr = Float(crossings) / Float(frame16k.count)

        if warmedFrames < 10 {
            noiseFloor = min(max(noiseFloor * 0.7 + rms * 0.3, 0.003), 0.04)
            warmedFrames += 1
        } else if rms < noiseFloor * 1.8 {
            noiseFloor = min(max(noiseFloor * 0.96 + rms * 0.04, 0.003), 0.05)
        }

        // Voice sits above the adaptive floor with moderate zero-crossing rate (rejects DC hum & hiss).
        let threshold = max(noiseFloor * 2.6, 0.018)
        let snr = rms / threshold
        let zcrPenalty: Float = (zcr > 0.45) ? 0.4 : 1.0
        let raw = max(0, min(1, (snr - 0.65) * 0.85)) * zcrPenalty
        return raw
    }
}

/// Loads `SileroVAD.mlmodelc` if available on device; falls back cleanly to `AdaptiveEnergyDetector`.
public actor CoreMLSileroDetector: SpeechDetector {
    private let fallback = AdaptiveEnergyDetector()
    #if canImport(CoreML)
        private var model: MLModel?
        private var stateH: MLMultiArray?
        private var stateC: MLMultiArray?
        private var loaded = false
    #endif
    private let modelURL: URL?

    public init(modelURL: URL? = nil) {
        self.modelURL = modelURL
    }

    public func reset() async {
        await fallback.reset()
        #if canImport(CoreML)
            stateH = try? MLMultiArray(shape: [2, 1, 64], dataType: .float32)
            stateC = try? MLMultiArray(shape: [2, 1, 64], dataType: .float32)
            zero(stateH)
            zero(stateC)
        #endif
    }

    public func score(frame16k: [Float]) async -> Float {
        #if canImport(CoreML)
            ensureLoaded()
            if let model, frame16k.count == 512, let prob = runSilero(model: model, frame: frame16k) {
                return prob
            }
        #endif
        return await fallback.score(frame16k: frame16k)
    }

    #if canImport(CoreML)
        private func ensureLoaded() {
            guard !loaded else { return }
            loaded = true
            let candidate = modelURL
                ?? Bundle.module.url(forResource: "SileroVAD", withExtension: "mlmodelc")
                ?? Self.supportModelURL()
            guard let candidate, FileManager.default.fileExists(atPath: candidate.path) else { return }
            let config = MLModelConfiguration()
            config.computeUnits = .cpuOnly
            model = try? MLModel(contentsOf: candidate, configuration: config)
            stateH = try? MLMultiArray(shape: [2, 1, 64], dataType: .float32)
            stateC = try? MLMultiArray(shape: [2, 1, 64], dataType: .float32)
            zero(stateH)
            zero(stateC)
        }

        private func runSilero(model: MLModel, frame: [Float]) -> Float? {
            guard
                let input = try? MLMultiArray(shape: [1, 512], dataType: .float32),
                let h = stateH,
                let c = stateC
            else { return nil }
            let ptr = input.dataPointer.bindMemory(to: Float.self, capacity: 512)
            frame.withUnsafeBufferPointer { src in
                if let base = src.baseAddress { ptr.update(from: base, count: 512) }
            }
            guard
                let provider = try? MLDictionaryFeatureProvider(dictionary: [
                    "input": MLFeatureValue(multiArray: input),
                    "h": MLFeatureValue(multiArray: h),
                    "c": MLFeatureValue(multiArray: c),
                ]),
                let out = try? model.prediction(from: provider),
                let prob = out.featureValue(for: "output")?.multiArrayValue?[0].floatValue
            else { return nil }
            if let nextH = out.featureValue(for: "hn")?.multiArrayValue { stateH = nextH }
            if let nextC = out.featureValue(for: "cn")?.multiArrayValue { stateC = nextC }
            return max(0, min(1, prob))
        }

        private func zero(_ array: MLMultiArray?) {
            guard let array else { return }
            let ptr = array.dataPointer.bindMemory(to: Float.self, capacity: array.count)
            ptr.initialize(repeating: 0, count: array.count)
        }

        private static func supportModelURL() -> URL? {
            let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            return base?.appendingPathComponent("Cooee/Speech/SileroVAD.mlmodelc")
        }
    #endif
}

/// Converts arbitrary `AVAudioPCMBuffer` input into 16 kHz mono float32 samples off the main actor.
public final class AudioResampler: @unchecked Sendable {
    public static let targetSampleRate: Double = 16_000
    private let targetFormat: AVAudioFormat
    private var converter: AVAudioConverter?
    private var lastSourceFormat: AVAudioFormat?

    public init() {
        self.targetFormat = AVAudioFormat(
            commonFormat: .pcmFormatFloat32, sampleRate: Self.targetSampleRate, channels: 1, interleaved: false)!
    }

    /// Resamples `buffer` into 16 kHz mono float32 samples and computes its normalized RMS level.
    public func convert(_ buffer: AVAudioPCMBuffer) -> (samples: [Float], rms: Float) {
        let srcFormat = buffer.format
        if srcFormat.sampleRate == Self.targetSampleRate,
            srcFormat.channelCount == 1,
            srcFormat.commonFormat == .pcmFormatFloat32,
            let channel = buffer.floatChannelData?[0]
        {
            let count = Int(buffer.frameLength)
            let samples = Array(UnsafeBufferPointer(start: channel, count: count))
            return (samples, Self.rms(of: samples))
        }

        if converter == nil || lastSourceFormat != srcFormat {
            converter = AVAudioConverter(from: srcFormat, to: targetFormat)
            lastSourceFormat = srcFormat
        }
        guard let converter else { return ([], 0) }
        let ratio = Self.targetSampleRate / max(srcFormat.sampleRate, 1)
        let capacity = max(1, AVAudioFrameCount(ceil(Double(buffer.frameLength) * ratio)) + 16)
        guard let out = AVAudioPCMBuffer(pcmFormat: targetFormat, frameCapacity: capacity) else { return ([], 0) }

        var supplied = false
        var err: NSError?
        converter.convert(to: out, error: &err) { _, status in
            if supplied {
                status.pointee = .noDataNow
                return nil
            }
            supplied = true
            status.pointee = .haveData
            return buffer
        }
        guard err == nil, let channel = out.floatChannelData?[0] else { return ([], 0) }
        let count = Int(out.frameLength)
        let samples = Array(UnsafeBufferPointer(start: channel, count: count))
        return (samples, Self.rms(of: samples))
    }

    /// Computes RMS energy in `0...1` for a sample slice.
    public static func rms(of samples: [Float]) -> Float {
        guard !samples.isEmpty else { return 0 }
        var sumSq: Float = 0
        for s in samples { sumSq += s * s }
        return min(1, sqrt(sumSq / Float(samples.count)))
    }

    /// Validates an `AVAudioInputNode` format before `installTap` so unavailable audio hardware
    /// (0 Hz / 0 channels) throws a typed error instead of aborting inside AVFoundation.
    public static func validateInputFormat(_ format: AVAudioFormat) throws -> AVAudioFormat {
        guard format.sampleRate.isFinite, format.sampleRate > 0, format.channelCount > 0 else {
            throw TranscribeError.microphoneUnavailable
        }
        return format
    }
}
