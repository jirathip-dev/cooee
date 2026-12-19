import SwiftUI

internal enum LabelRole { case kind, header, group, section, title, button, chip, back, said, picked }

extension Look {
    internal func label(_ role: LabelRole, _ text: String) -> String {
        switch role {
        case .kind, .header, .group: text.uppercased()
        case .back: "‹ " + text
        default: text
        }
    }

    internal func radius(_ value: CGFloat, least: CGFloat = 0) -> CGFloat { max(value, least) }
}

extension View {
    internal func ui(_ size: CGFloat, _ weight: Font.Weight = .regular, _ look: Look) -> some View {
        modifier(TextSize(size: size, weight: weight))
    }

    internal func surface(_ look: Look, radius: CGFloat = 22, interactive: Bool = false) -> some View {
        modifier(Surface(look: look, radius: radius, interactive: interactive))
    }

    internal func chip(_ look: Look) -> some View { surface(look, radius: 99, interactive: true) }

    @ViewBuilder internal func chip(_ fill: Color, radius: CGFloat? = nil) -> some View {
        if let radius { background(fill, in: .rect(cornerRadius: radius)) } else { background(fill, in: .capsule) }
    }
}

internal struct TextSize: ViewModifier {
    private static let cap = DynamicTypeSize.xxxLarge
    private static let bodyPoints = Dictionary(
        uniqueKeysWithValues: zip(
            DynamicTypeSize.allCases, [14, 15, 16, 17, 19, 21, 23, 28, 33, 40, 47, 53] as [CGFloat]))
    @Environment(\.dynamicTypeSize) private var textSize
    internal let size: CGFloat
    internal let weight: Font.Weight

    private var scale: CGFloat {
        let base = Self.bodyPoints[.large] ?? 17
        return (Self.bodyPoints[min(textSize, Self.cap)] ?? base) / base
    }

    internal func body(content: Content) -> some View {
        content.font(.system(size: size * scale, weight: weight))
    }
}

internal struct Surface: ViewModifier {
    internal let look: Look
    internal let radius: CGFloat
    internal let interactive: Bool

    internal func body(content: Content) -> some View {
        if look.still {
            content.background(stillGlass(look.palette)).overlay(stillRim(look.palette))
        } else {
            content.glassEffect(interactive ? .regular.interactive() : .regular, in: .rect(cornerRadius: radius))
        }
    }

    private func stillGlass(_ palette: Palette) -> some View {
        RoundedRectangle(cornerRadius: radius)
            .fill(palette.dark ? Color.white.opacity(0.09) : Color.white.opacity(0.62))
            .shadow(color: .black.opacity(palette.dark ? 0.35 : 0.10), radius: 10, y: 4)
    }

    private func stillRim(_ palette: Palette) -> some View {
        let rim = [Color.white.opacity(palette.dark ? 0.28 : 0.9), .white.opacity(0.04)]
        return RoundedRectangle(cornerRadius: radius).strokeBorder(
            LinearGradient(colors: rim, startPoint: .topLeading, endPoint: .bottomTrailing), lineWidth: 1)
    }
}

internal struct Backdrop: View {
    @Environment(\.look) private var look

    internal var body: some View { look.palette.background.ignoresSafeArea() }
}
