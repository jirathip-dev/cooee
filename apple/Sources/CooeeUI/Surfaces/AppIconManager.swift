// Alternate 3D Bird App Icons (`assets/Assets.xcassets/`: Galah primary, Cockatoo, Budgie, Wren)
// with persistence and macOS icon squircle shaping.
import CooeeFFI
import CoreGraphics
import Foundation
import SwiftUI

/// The four shipped 3D bird app icons matching `Assets.xcassets` (`AppIcon`, `BirdsCockatoo`, `BirdsBudgie`, `BirdsWren`).
public enum AppIconChoice: String, CaseIterable, Codable, Identifiable, Sendable {
    case galah
    case cockatoo
    case budgie
    case wren

    public static let primary: AppIconChoice = .galah

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .galah: "Galah"
        case .cockatoo: "Cockatoo"
        case .budgie: "Budgie"
        case .wren: "Wren"
        }
    }

    /// Asset catalog icon set name (`BirdsGalah`, `BirdsCockatoo`, `BirdsBudgie`, `BirdsWren`).
    public var assetName: String { "Birds\(title)" }

    /// Preview imageset name in `Assets.xcassets`.
    public var previewAssetName: String { "\(assetName)Preview" }

    /// Value passed to `UIApplication.shared.setAlternateIconName(_:)` (`nil` selects primary `AppIcon`).
    public var alternateIconName: String? { self == .primary ? nil : assetName }

    /// Fallback 3D bird rendered when preview image assets are not in the test bundle.
    public var bird: PersonaBird {
        switch self {
        case .galah: PersonaBird(species: .galah, colorway: 0)
        case .cockatoo: PersonaBird(species: .cockatoo, colorway: 1)
        case .budgie: PersonaBird(species: .budgie, colorway: 2)
        case .wren: PersonaBird(species: .wren, colorway: 0)
        }
    }

    private static let defaultsKey = "cooee.appIcon"

    public static func load(from defaults: UserDefaults = .standard) -> AppIconChoice {
        guard let raw = defaults.string(forKey: defaultsKey), let choice = AppIconChoice(rawValue: raw) else {
            return .primary
        }
        return choice
    }

    public func save(to defaults: UserDefaults = .standard) {
        defaults.set(rawValue, forKey: Self.defaultsKey)
    }

    /// Renders a square artwork image onto Apple's macOS 1024px squircle icon grid with drop shadow.
    public static func macGridImage(from art: CGImage, side: Int = 1024) -> CGImage? {
        guard side > 0 else { return nil }
        let scale = CGFloat(side) / 1024
        let context = CGContext(
            data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        guard let context else { return nil }
        context.scaleBy(x: scale, y: scale)
        let body = CGRect(x: 100, y: 100, width: 824, height: 824)
        context.setShadow(
            offset: CGSize(width: 0, height: -10 * scale), blur: 20 * scale, color: CGColor(gray: 0, alpha: 0.3))
        context.beginTransparencyLayer(auxiliaryInfo: nil)
        context.addPath(RoundedRectangle(cornerRadius: 185.4, style: .continuous).path(in: body).cgPath)
        context.clip()
        context.draw(art, in: body)
        context.endTransparencyLayer()
        return context.makeImage()
    }
}

/// Preview tile for an `AppIconChoice`: uses the high-res `Assets.xcassets` preview when present,
/// falling back to the live/still Rust 3D `BirdView` in SwiftPM tests.
public struct AppIconPreview: View {
    public let choice: AppIconChoice
    public let size: CGFloat

    public init(choice: AppIconChoice, size: CGFloat) {
        self.choice = choice
        self.size = size
    }

    public var body: some View {
        Group {
            if let image = Self.bundleImage(named: choice.previewAssetName) {
                image.resizable().scaledToFill()
            } else {
                BirdView(bird: choice.bird, mood: .idle, size: size)
            }
        }
        .frame(width: size, height: size)
        .clipShape(.rect(cornerRadius: size * 0.224, style: .continuous))
    }

    private static func bundleImage(named name: String) -> Image? {
        #if os(macOS)
            guard let ns = NSImage(named: name) else { return nil }
            return Image(nsImage: ns)
        #else
            guard let ui = UIImage(named: name) else { return nil }
            return Image(uiImage: ui)
        #endif
    }
}
