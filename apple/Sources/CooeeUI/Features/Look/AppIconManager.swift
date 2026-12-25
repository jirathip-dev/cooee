// Alternate 3D Bird App Icons (`assets/Assets.xcassets/`: Galah primary, Cockatoo, Budgie, Wren)
// with persistence and macOS icon squircle shaping.
import CooeeFFI
import CoreGraphics
import Foundation
import Observation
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

/// The chosen app icon.
@MainActor @Observable
public final class AppIconModel {
    public private(set) var choice = AppIconChoice.load()
    /// Tells the app to show the icon; the app sets it.
    @ObservationIgnored public var onChange: ((AppIconChoice) -> Void)?

    internal init() {}

    public func select(_ next: AppIconChoice) {
        choice = next
        next.save()
        onChange?(next)
    }
}
