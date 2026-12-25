// Bird audio and Core Haptics feedback: synthesises species-specific PCM in Rust and plays bundled
// `pet.ahap` / `poke.ahap` patterns (including continuous dynamic pet intensity) via Core Haptics.
import AVFoundation
import CooeeFFI
import Foundation

#if canImport(CoreHaptics)
    import CoreHaptics
#endif

/// Plays bird touch feedback (audio chirp/trill + Core Haptics).
public protocol BirdFeedbackService: Sendable {
    func react(species: BirdSpecies, colorway: UInt8, touch: BirdTouchKind) async
    func hapticOnly(touch: BirdTouchKind) async
}

/// Live bird audio + Core Haptics engine.
public actor LiveBirdFeedback: BirdFeedbackService {
    public static let shared = LiveBirdFeedback()

    private var engine: AVAudioEngine?
    private var player: AVAudioPlayerNode?
    private var format: AVAudioFormat?
    private var soundEnabled: Bool

    #if canImport(CoreHaptics)
        private var haptics: CHHapticEngine?
        private var petPlayer: CHHapticAdvancedPatternPlayer?
    #endif

    public init(soundEnabled: Bool = true) {
        self.soundEnabled = soundEnabled
    }

    public func react(species: BirdSpecies, colorway: UInt8, touch: BirdTouchKind) async {
        playHaptic(birdHapticCue(touch: touch))
        guard soundEnabled else { return }
        if let sound = synthesizeBirdSound(species: species, colorway: colorway, touch: touch) {
            playSound(sound)
        }
    }

    public func hapticOnly(touch: BirdTouchKind) async {
        playHaptic(birdHapticCue(touch: touch))
    }

    /// Resolves the bundled `.ahap` file for `cue`, if one exists.
    public nonisolated static func ahapURL(for cue: HapticCue) -> URL? {
        let name: String
        switch cue {
        case .pokeAhap: name = "poke"
        case .petStartAhap: name = "pet"
        case .none, .petIntensity, .petStop, .transient: return nil
        }
        return Bundle.module.url(forResource: name, withExtension: "ahap", subdirectory: "Haptics")
            ?? Bundle.module.url(forResource: name, withExtension: "ahap")
    }

    private func playSound(_ sound: BirdSound) {
        guard !sound.samples.isEmpty else { return }
        let sampleRate = Double(sound.sampleRate)
        guard
            let fmt = AVAudioFormat(
                commonFormat: .pcmFormatFloat32, sampleRate: sampleRate, channels: 1, interleaved: false)
        else { return }
        guard let buffer = AVAudioPCMBuffer(pcmFormat: fmt, frameCapacity: AVAudioFrameCount(sound.samples.count))
        else { return }
        buffer.frameLength = AVAudioFrameCount(sound.samples.count)
        guard let dst = buffer.floatChannelData?[0] else { return }
        sound.samples.withUnsafeBufferPointer { src in
            guard let base = src.baseAddress else { return }
            dst.update(from: base, count: sound.samples.count)
        }

        do {
            let (eng, node) = try ensureAudioEngine(format: fmt)
            if !eng.isRunning { try eng.start() }
            node.scheduleBuffer(buffer, at: nil, options: [], completionHandler: nil)
            if !node.isPlaying { node.play() }
        } catch {
            // Audio device unavailable (e.g. headless CI) — degrade silently.
        }
    }

    private func ensureAudioEngine(format: AVAudioFormat) throws -> (AVAudioEngine, AVAudioPlayerNode) {
        if let engine, let player, self.format == format {
            return (engine, player)
        }
        player?.stop()
        engine?.stop()
        self.player = nil
        self.engine = nil
        self.format = nil

        let eng = AVAudioEngine()
        let node = AVAudioPlayerNode()
        eng.attach(node)
        eng.connect(node, to: eng.mainMixerNode, format: format)
        eng.prepare()
        try eng.start()
        self.engine = eng
        self.player = node
        self.format = format
        return (eng, node)
    }

    private func playHaptic(_ cue: HapticCue) {
        #if canImport(CoreHaptics)
            guard CHHapticEngine.capabilitiesForHardware().supportsHaptics else { return }
            do {
                switch cue {
                case .none:
                    return
                case .pokeAhap:
                    if let url = Self.ahapURL(for: cue) {
                        try ensureHaptics().playPattern(from: url)
                    }
                case .petStartAhap:
                    try startPetLoop()
                case .petIntensity(let value):
                    let param = CHHapticDynamicParameter(
                        parameterID: .hapticIntensityControl, value: max(0, min(1, value)), relativeTime: 0)
                    try petPlayer?.sendParameters([param], atTime: CHHapticTimeImmediate)
                case .petStop:
                    try? petPlayer?.stop(atTime: CHHapticTimeImmediate)
                    petPlayer = nil
                case .transient(let intensity, let sharpness):
                    let pattern = try transientPattern(intensity: intensity, sharpness: sharpness)
                    let player = try ensureHaptics().makePlayer(with: pattern)
                    try player.start(atTime: CHHapticTimeImmediate)
                }
            } catch {
                // Haptics unavailable or stopped in background.
            }
        #endif
    }

    #if canImport(CoreHaptics)
        private func ensureHaptics() throws -> CHHapticEngine {
            if let haptics {
                try? haptics.start()
                return haptics
            }
            let eng = try CHHapticEngine()
            eng.isAutoShutdownEnabled = true
            try eng.start()
            haptics = eng
            return eng
        }

        private func startPetLoop() throws {
            try? petPlayer?.stop(atTime: CHHapticTimeImmediate)
            petPlayer = nil
            guard let url = Self.ahapURL(for: .petStartAhap) else { return }
            let eng = try ensureHaptics()
            let pattern = try CHHapticPattern(contentsOf: url)
            let adv = try eng.makeAdvancedPlayer(with: pattern)
            adv.loopEnabled = true
            try adv.start(atTime: CHHapticTimeImmediate)
            petPlayer = adv
        }

        private func transientPattern(intensity: Float, sharpness: Float) throws -> CHHapticPattern {
            let event = CHHapticEvent(
                eventType: .hapticTransient,
                parameters: [
                    CHHapticEventParameter(parameterID: .hapticIntensity, value: max(0, min(1, intensity))),
                    CHHapticEventParameter(parameterID: .hapticSharpness, value: max(0, min(1, sharpness))),
                ],
                relativeTime: 0
            )
            return try CHHapticPattern(events: [event], parameters: [])
        }
    #endif
}
