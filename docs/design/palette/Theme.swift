import CooeeCore
import SwiftUI

public struct Palette: Sendable, Hashable {
    public static let cooeeDark = Palette(
        background: .hex(0x141414), card: .hex(0x232323), edge: .hex(0x333333), line: .hex(0x262626),
        foreground: .hex(0xf5f5f5), mute: .hex(0x9e9e9e), lead: .hex(0x1a8cff), link: .hex(0x1a8cff),
        green: .hex(0x30d158), amber: .hex(0xff9f0a), red: .hex(0xff453a), purple: .hex(0x1a8cff),
        cyan: .hex(0x1a8cff), dark: true
    )
    public static let cooeeLight = Palette(
        background: .hex(0xfcfcfc), card: .hex(0xefefef), edge: .hex(0xdadada), line: .hex(0xe8e8e8),
        foreground: .hex(0x141414), mute: .hex(0x616161), lead: .hex(0x0062cc), link: .hex(0x0062cc),
        green: .hex(0x187a33), amber: .hex(0x995700), red: .hex(0xd70015), purple: .hex(0x0062cc),
        cyan: .hex(0x0062cc), dark: false
    )

    public var background: Color
    public var card: Color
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

    public static func cooee(_ scheme: ColorScheme) -> Palette { scheme == .dark ? cooeeDark : cooeeLight }

    public func tint(_ tint: Tint) -> Color {
        switch tint {
        case .lead: lead
        case .link: link
        case .cyan: cyan
        case .purple: purple
        case .green: green
        case .amber: amber
        }
    }
}

extension Color {
    internal static func hex(_ value: UInt32) -> Color {
        Color(
            red: Double((value >> 16) & 0xff) / 255,
            green: Double((value >> 8) & 0xff) / 255,
            blue: Double(value & 0xff) / 255
        )
    }

    internal static func hex(_ token: String) -> Color? {
        token.count == 7 && token.hasPrefix("#") ? UInt32(token.dropFirst(), radix: 16).map(hex) : nil
    }
}

public struct Look: Sendable {
    public var palette: Palette
    public var still: Bool
    public var moving = false
    public var calm = Calm.full

    public init(palette: Palette = .cooeeDark, still: Bool = false) {
        self.palette = palette
        self.still = still
    }
}

private struct LookKey: EnvironmentKey {
    fileprivate static let defaultValue = Look()
}

extension EnvironmentValues {
    public var look: Look {
        get { self[LookKey.self] }
        set { self[LookKey.self] = newValue }
    }
}

extension Palette {
    internal func tone(_ name: String?) -> Color? {
        switch name {
        case "ok", "done": green
        case "warn", "needs": amber
        case "bad", "fail": red
        case "info": link
        case "working": cyan
        case "accent": lead
        case "mute", "idle": mute
        default: nil
        }
    }
}
