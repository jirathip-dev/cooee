// A persona's live 3D bird & voice waveform (rule 4): every pixel from the Rust wgpu renderer
// (`BirdStage` on a `CAMetalLayer`), never a Swift Metal pipeline. Supports interactive pet/poke
// gestures with Rust PCM chirps and Core Haptics (`pet.ahap` / `poke.ahap`).
import CooeeFFI
import SwiftUI

/// Pure state machine for interactive bird petting gestures; ensures `.petEnded` is always emitted
/// once when a drag ends normally, is cancelled by the system, or leaves the active view/scene.
internal struct BirdPetState: Equatable, Sendable {
    private(set) var active = false

    mutating func dragChanged(speed: Float) -> BirdTouchKind {
        if !active {
            active = true
            return .petBegan
        }
        return .pet(speed: max(0.15, min(1, speed)))
    }

    mutating func end() -> BirdTouchKind? {
        guard active else { return nil }
        active = false
        return .petEnded
    }
}

/// A bird at `size` points in `mood`, optionally reactive to audio levels and pet/poke touches.
public struct BirdView: View {
    @Environment(\.look) private var look
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    @State private var touchSignal: BirdTouchSignal?
    @State private var touchSeq: UInt64 = 0
    @State private var petState = BirdPetState()
    @GestureState private var petDragging = false
    @State private var hold: Task<Void, Never>?
    private let cue: BirdCue
    private let cached: Bool

    public let bird: PersonaBird
    public let mood: BirdMood
    public let size: CGFloat
    public let audioLevel: Float
    public let interactive: Bool
    private let feedback: BirdFeedbackService

    public init(
        bird: PersonaBird,
        mood: BirdMood = .idle,
        size: CGFloat,
        audioLevel: Float = 0,
        interactive: Bool = false,
        feedback: BirdFeedbackService = LiveBirdFeedback.shared,
        cue: BirdCue = .rest,
        cached: Bool = false
    ) {
        self.bird = bird
        self.mood = mood
        self.size = size
        self.audioLevel = audioLevel
        self.interactive = interactive
        self.feedback = feedback
        self.cue = cue
        self.cached = cached
    }

    public var body: some View {
        let base = Group {
            if (cached || look.still || BirdHost.simulator || reduceMotion),
                let image = PortraitSheet.image(bird, night: look.palette.dark) {
                Image(decorative: image, scale: 2).resizable().interpolation(.high)
            } else if look.still || BirdHost.simulator || reduceMotion || cached {
                StillBird(bird: bird, mood: mood, size: size, dark: look.palette.dark)
            } else {
                LiveBird(frame: frame(0), size: size, mode: .bird, touch: touchSignal, cue: cue)
            }
        }
        .frame(width: size, height: size)
        .accessibilityLabel(Text(bird.species.name))

        if interactive && !look.still {
            base
                .contentShape(.circle)
                .gesture(touchGesture)
                .accessibilityAddTraits(.isButton)
                .accessibilityAction { trigger(.poke) }
                .accessibilityAction(named: "Pet bird") { petForAMoment() }
                .onChange(of: petDragging) { wasDragging, isDragging in
                    if wasDragging, !isDragging { endPetIfActive() }
                }
                .onChange(of: scenePhase) { _, phase in
                    if phase != .active { endPetIfActive() }
                }
                .onDisappear { endPetIfActive() }
        } else {
            base
        }
    }

    private var touchGesture: some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($petDragging) { _, state, _ in state = true }
            .onChanged { value in
                if hold == nil && !petState.active {
                    hold = Task { @MainActor in
                        try? await Task.sleep(for: .milliseconds(380))
                        guard !Task.isCancelled, !petState.active else { return }
                        trigger(petState.dragChanged(speed: 0.3))
                    }
                }
                if petState.active || hypot(value.translation.width, value.translation.height) >= 8 {
                    hold?.cancel()
                    let speed = Float(min(1, hypot(value.velocity.width, value.velocity.height) / 600))
                    trigger(petState.dragChanged(speed: speed))
                }
            }
            .onEnded { _ in
                if !petState.active { trigger(.poke) }
                endPetIfActive()
            }
    }

    private func petForAMoment() {
        endPetIfActive()
        trigger(petState.dragChanged(speed: 0.3))
        hold = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(800))
            if !Task.isCancelled { endPetIfActive() }
        }
    }

    private func endPetIfActive() {
        hold?.cancel()
        hold = nil
        if let ended = petState.end() {
            trigger(ended)
        }
    }

    private func trigger(_ kind: BirdTouchKind) {
        touchSeq &+= 1
        touchSignal = BirdTouchSignal(id: touchSeq, kind: kind)
        let species = bird.species
        let colorway = bird.colorway
        let svc = feedback
        Task { await svc.react(species: species, colorway: colorway, touch: kind) }
    }

    private func frame(_ t: Float) -> StageFrame {
        StageFrame(
            species: bird.species, colorway: bird.colorway, mood: mood, elapsedSecs: t,
            audioLevel: audioLevel, dark: look.palette.dark)
    }
}

/// Live voice waveform drawn by the Rust wgpu shader (`BirdStage.drawWaveform`), with a static bar
/// stand-in when rendering still snapshots or running on the iOS Simulator.
public struct WaveformView: View {
    @Environment(\.look) private var look
    public let bird: PersonaBird
    public let mood: BirdMood
    public let audioLevel: Float

    public init(bird: PersonaBird, mood: BirdMood, audioLevel: Float) {
        self.bird = bird
        self.mood = mood
        self.audioLevel = audioLevel
    }

    public var body: some View {
        if look.still || BirdHost.simulator {
            Wave(bars: Self.stillBars(level: audioLevel), progress: 1, tint: bird.species.plumage)
        } else {
            LiveBird(
                frame: StageFrame(
                    species: bird.species, colorway: bird.colorway, mood: mood, elapsedSecs: 0,
                    audioLevel: audioLevel, dark: look.palette.dark),
                size: 54,
                mode: .waveform
            )
        }
    }

    private static func stillBars(level: Float) -> [Float] {
        let boost = max(0.25, min(1, level + 0.3))
        let base: [Float] = [0.22, 0.4, 0.7, 0.95, 0.6, 0.85, 1.0, 0.72, 0.88, 0.55, 0.76, 0.42, 0.25]
        return base.map { $0 * boost }
    }
}

extension BirdSpecies {
    public var name: String { "\(self)".prefix(1).uppercased() + "\(self)".dropFirst() }

    /// Its plumage's main colour, for the disc drawn where no GPU can.
    internal var plumage: Color {
        switch self {
        case .galah: .hex(0xf08aa0)
        case .budgie: .hex(0x8fd16a)
        case .cockatoo: .hex(0xf3e7c4)
        case .wren: .hex(0x5b8ff0)
        case .kookaburra: .hex(0xb38a5a)
        case .magpie: .hex(0x3a3a3a)
        case .rosella: .hex(0xe04b3a)
        case .lorikeet: .hex(0x3cb371)
        }
    }
}

internal enum BirdHost {
    #if targetEnvironment(simulator)
        static let simulator = true
    #else
        static let simulator = false
    #endif
}

/// Offscreen birds, drawn once per bird, mood and size, and kept.
@MainActor
public final class BirdPictures {
    public static let shared = BirdPictures()
    private var pictures: [String: CGImage] = [:]
    private var offscreen: BirdOffscreen?
    private var failed = false

    private static func key(_ frame: StageFrame, _ px: UInt32) -> String {
        "\(frame.species)-\(frame.colorway)-\(frame.mood)-\(frame.dark)-\(px)"
    }

    internal func picture(_ frame: StageFrame, px: UInt32) -> CGImage? { pictures[Self.key(frame, px)] }

    /// Draws `frame` at `px` pixels square unless it's kept; `nil` once the GPU refused.
    @discardableResult
    public func draw(_ frame: StageFrame, px: UInt32) async -> CGImage? {
        if let kept = picture(frame, px: px) { return kept }
        guard !failed, !BirdHost.simulator else { return nil }
        do {
            let birds = try await opened()
            let image = try await birds.bird(frame: frame, width: px, height: px)
            guard let cg = Self.image(image) else { return nil }
            pictures[Self.key(frame, px)] = cg
            return cg
        } catch {
            failed = true
            return nil
        }
    }

    private func opened() async throws -> BirdOffscreen {
        if let offscreen { return offscreen }
        let birds = try await BirdOffscreen(maxSide: 512)
        offscreen = birds
        return birds
    }

    private static func image(_ image: BirdImage) -> CGImage? {
        let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue)
        guard let provider = CGDataProvider(data: image.rgba as CFData) else { return nil }
        return CGImage(
            width: Int(image.width), height: Int(image.height), bitsPerComponent: 8, bitsPerPixel: 32,
            bytesPerRow: Int(image.width) * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: info,
            provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }
}

internal struct StillBird: View {
    let bird: PersonaBird
    let mood: BirdMood
    let size: CGFloat
    let dark: Bool
    @State private var image: CGImage?

    private var frame: StageFrame {
        StageFrame(
            species: bird.species, colorway: bird.colorway, mood: mood, elapsedSecs: 0.5, audioLevel: 0, dark: dark)
    }

    private var px: UInt32 { UInt32(min(512, size * 2)) }
    private var key: String { "\(bird.species)-\(bird.colorway)-\(mood)-\(dark)-\(px)" }

    var body: some View {
        let kept = BirdPictures.shared.picture(frame, px: px) ?? image
        Group {
            if let kept {
                Image(decorative: kept, scale: 2)
                    .resizable()
            } else {
                Circle().fill(bird.species.plumage.gradient).padding(size * 0.12)
            }
        }
        .task(id: key) { image = await BirdPictures.shared.draw(frame, px: px) }
    }
}
