// The Cooee palette and the Look the views read from the environment (from `docs/design`).
import SwiftUI

/// One theme's colours.
public struct Palette: Sendable, Hashable {
    public static let cooeeDark = Palette(
        background: .hex(0x141414), card: .hex(0x232323), raised: .hex(0x303030), edge: .hex(0x333333), line: .hex(0x262626),
        foreground: .hex(0xf5f5f5), mute: .hex(0x9e9e9e), lead: .hex(0x1a8cff), link: .hex(0x1a8cff),
        green: .hex(0x30d158), amber: .hex(0xff9f0a), red: .hex(0xff453a), purple: .hex(0x1a8cff),
        cyan: .hex(0x1a8cff), dark: true
    )
    public static let cooeeLight = Palette(
        background: .hex(0xfcfcfc), card: .hex(0xefefef), raised: .hex(0xe4e4e4), edge: .hex(0xdadada), line: .hex(0xe8e8e8),
        foreground: .hex(0x141414), mute: .hex(0x616161), lead: .hex(0x0062cc), link: .hex(0x0062cc),
        green: .hex(0x187a33), amber: .hex(0x995700), red: .hex(0xd70015), purple: .hex(0x0062cc),
        cyan: .hex(0x0062cc), dark: false
    )

    public var background: Color
    public var card: Color
    /// A quieter button.
    public var raised: Color
    public var edge: Color
    public var line: Color
    public var foreground: Color
    public var mute: Color
    public var lead: Color
    public var link: Color
    public var green: Color
    public var amber: Color
    public var red: Color
    public var purple: Color
    public var cyan: Color
    public var dark: Bool

    /// Text on a bubble in a bot's colour.
    public var onBubble: Color { dark ? .white : foreground }

    public static func cooee(_ scheme: ColorScheme) -> Palette { scheme == .dark ? cooeeDark : cooeeLight }
}

extension Color {
    internal static func hex(_ value: UInt32) -> Color {
        Color(
            red: Double((value >> 16) & 0xff) / 255,
            green: Double((value >> 8) & 0xff) / 255,
            blue: Double(value & 0xff) / 255
        )
    }
}

/// The system provides the initial appearance. Only an explicit choice overrides it.
enum AppAppearance: String, CaseIterable {
    case light, dark
    var scheme: ColorScheme { self == .dark ? .dark : .light }
}

/// What every view draws with: the palette, and `still` for a render where Liquid Glass can't draw.
public struct Look: Sendable {
    public var palette: Palette
    public var still: Bool

    public init(palette: Palette = .cooeeDark, still: Bool = false) {
        self.palette = palette
        self.still = still
    }
}

private struct LookKey: EnvironmentKey {
    static let defaultValue = Look()
}

extension EnvironmentValues {
    public var look: Look {
        get { self[LookKey.self] }
        set { self[LookKey.self] = newValue }
    }
}
