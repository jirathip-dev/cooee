// Liquid Glass and its still stand-in, text sizes, chips (from `docs/design/palette/Look+Style.swift`).
import SwiftUI

extension View {
    /// Text at `size` points that grows with Dynamic Type up to xxxLarge, in the look's face.
    internal func ui(_ size: CGFloat, _ weight: Font.Weight = .regular, _ look: Look) -> some View {
        modifier(TextSize(size: size, weight: weight, design: look.design))
    }

    /// The look's surface: Liquid Glass in Modern, its still stand-in in a render, a ruled or wood card otherwise.
    internal func surface(_ look: Look, radius: CGFloat = 22, interactive: Bool = false) -> some View {
        modifier(Surface(look: look, radius: radius, interactive: interactive))
    }

    /// A round glass button's face.
    internal func roundGlass(_ look: Look, size: CGFloat = 42) -> some View {
        frame(width: size, height: size).surface(look, radius: size / 2, interactive: true)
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
    internal let design: Font.Design

    private var scale: CGFloat {
        let base = Self.bodyPoints[.large] ?? 17
        return (Self.bodyPoints[min(textSize, Self.cap)] ?? base) / base
    }

    internal func body(content: Content) -> some View {
        content.font(.system(size: size * scale, weight: weight, design: design))
    }
}

internal struct Surface: ViewModifier {
    internal let look: Look
    internal let radius: CGFloat
    internal let interactive: Bool

    internal func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: look.radius(radius))
        switch look.mode {
        case .modern where !look.still:
            content.glassEffect(interactive ? .regular.interactive() : .regular, in: shape)
        case .modern:
            content.background(stillGlass(shape)).overlay(stillRim(shape))
        case .terminal:
            content.background(look.palette.background).overlay(shape.strokeBorder(look.palette.mute, lineWidth: 1))
        case .scene:
            content.background(look.cardFill, in: shape).overlay(shape.strokeBorder(look.cardEdge, lineWidth: 1.5))
        }
    }

    private func stillGlass(_ shape: RoundedRectangle) -> some View {
        let dark = look.palette.dark
        return shape.fill(dark ? Color.white.opacity(0.09) : Color.white.opacity(0.62))
            .shadow(color: .black.opacity(dark ? 0.35 : 0.10), radius: 10, y: 4)
    }

    private func stillRim(_ shape: RoundedRectangle) -> some View {
        let rim = [Color.white.opacity(look.palette.dark ? 0.28 : 0.9), .white.opacity(0.04)]
        return shape.strokeBorder(
            LinearGradient(colors: rim, startPoint: .topLeading, endPoint: .bottomTrailing), lineWidth: 1)
    }
}

/// The screen's background.
internal struct Backdrop: View {
    @Environment(\.look) private var look

    internal var body: some View { look.palette.background.ignoresSafeArea() }
}
