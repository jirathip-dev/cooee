// A persona's live 3D bird (rule 4): every pixel from the Rust wgpu renderer (`BirdStage` on a `CAMetalLayer`),
// never a Swift Metal pipeline. A still render (screenshots) and the Simulator, where wgpu's Metal backend can't
// run, draw the bird offscreen once instead, or its colour disc when no GPU is there at all.
import CooeeFFI
import SwiftUI

/// A bird at `size` points in `mood`.
public struct BirdView: View {
    @Environment(\.look) private var look
    @Environment(\.colorScheme) private var scheme
    public let bird: PersonaBird
    public let mood: BirdMood
    public let size: CGFloat

    public init(bird: PersonaBird, mood: BirdMood = .idle, size: CGFloat) {
        self.bird = bird
        self.mood = mood
        self.size = size
    }

    public var body: some View {
        Group {
            if look.still || BirdHost.simulator {
                StillBird(bird: bird, mood: mood, size: size, dark: look.palette.dark)
            } else {
                LiveBird(frame: frame(0), size: size)
            }
        }
        .frame(width: size, height: size)
        .accessibilityLabel(Text(bird.species.name))
    }

    private func frame(_ t: Float) -> StageFrame {
        StageFrame(
            species: bird.species, colorway: bird.colorway, mood: mood, elapsedSecs: t, audioLevel: 0,
            dark: look.palette.dark)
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
