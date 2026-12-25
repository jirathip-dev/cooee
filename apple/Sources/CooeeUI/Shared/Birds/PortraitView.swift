// Geometry and accents come from the Rust renderer. Size means the visible crest-to-foot height.
import CooeeFFI
import ImageIO
import SwiftUI

extension PersonaBird {
    func portrait(dark: Bool) -> BirdPortrait {
        birdPortrait(species: species, colorway: colorway, dark: dark)
    }
}

extension ChatModel {
    /// The owner's bubble here: the bot's colour, or grey in a chat without one.
    func bubble(_ look: Look) -> Color {
        guard let bird = persona?.bird else { return look.palette.raised }
        return .hex(bird.portrait(dark: look.palette.dark).bubble)
    }
}

/// Two renderer-produced sheets for still rows, Reduce Motion and simulator previews.
/// A crop shares its sheet's storage. No display link or individual GPU readback per idle row.
@MainActor
enum PortraitSheet {
    private static let light = sheet("light")
    private static let dark = sheet("dark")

    private static func sheet(_ name: String) -> CGImage? {
        guard let url = Bundle.module.url(forResource: name, withExtension: "png", subdirectory: "Portraits"),
            let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(src, 0, [kCGImageSourceShouldCacheImmediately: true] as CFDictionary)
    }

    static func image(_ bird: PersonaBird, night: Bool) -> CGImage? {
        guard let sheet = night ? dark : light else { return nil }
        let index = Int(bird.portrait(dark: night).index)
        let side = sheet.width / 4
        return sheet.cropping(to: CGRect(x: index % 4 * side, y: index / 4 * side, width: side, height: side))
    }
}

struct PortraitView: View {
    let bird: PersonaBird
    var mood: BirdMood = .idle
    let height: CGFloat
    var interactive = false
    var still = false
    var cue: BirdCue = .rest

    var body: some View {
        let metrics = bird.portrait(dark: false)
        let side = CGFloat(metrics.scale) * height
        BirdView(bird: bird, mood: mood, size: side, interactive: interactive, cue: cue, cached: still)
            .offset(y: CGFloat(metrics.top) * height)
            .frame(width: height * 1.06, height: height, alignment: .top)
            .contentShape(.rect)
    }
}
