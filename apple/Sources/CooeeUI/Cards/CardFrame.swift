// A card's frame (`docs/design/v1` chat-card, chat-cards-more): the card fill, a coloured bar down its left edge,
// its kind's icon and word, the title, then its body.
import CooeeFFI
import SwiftUI

internal struct CardFrame<Content: View>: View {
    @Environment(\.look) private var look
    let accent: Color
    let symbol: String
    let word: String
    let title: String
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if !word.isEmpty {
                HStack(spacing: 8) {
                    Image(systemName: symbol).font(.system(size: 14, weight: .semibold))
                    Text(look.mode == .terminal ? "## \(word)" : word).ui(14, .semibold, look)
                }
                .foregroundStyle(accent)
            }
            if !title.isEmpty {
                Text(title).ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
            }
            content
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(look.cardFill, in: .rect(cornerRadius: look.radius(18)))
        .overlay(alignment: .leading) {
            Rectangle().fill(accent).frame(width: 3).padding(.vertical, 18)
        }
        .overlay {
            RoundedRectangle(cornerRadius: look.radius(18))
                .strokeBorder(look.mode == .scene ? look.cardEdge : look.palette.edge, lineWidth: 1)
        }
    }
}

/// A card's main button: filled with `tint` and dark text, the full width (or its share of a row).
internal struct FilledButton: View {
    @Environment(\.look) private var look
    let label: String
    let tint: Color
    var faceId = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if faceId { Image(systemName: "faceid") }
                Text(look.mode == .terminal ? "[ \(label) ]" : label)
            }
            .ui(17, .semibold, look)
            .foregroundStyle(look.mode == .terminal ? tint : Color.black.opacity(0.85))
            .frame(maxWidth: .infinity, minHeight: 48)
            .background(look.mode == .terminal ? Color.clear : tint, in: .capsule)
        }
        .buttonStyle(.plain)
    }
}

/// A card's quieter option: its label in `tint`.
internal struct TextButton: View {
    @Environment(\.look) private var look
    let label: String
    let tint: Color
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(look.mode == .terminal ? "[ \(label) ]" : label)
                .ui(17, .regular, look).foregroundStyle(tint)
                .frame(maxWidth: .infinity, minHeight: 44)
        }
        .buttonStyle(.plain)
    }
}

/// A settled card's line.
internal struct SettledLine: View {
    @Environment(\.look) private var look
    let text: String
    var failed = false

    var body: some View {
        Text(text).ui(14, .medium, look).foregroundStyle(failed ? look.palette.red : look.palette.green)
    }
}

/// Muted soft tints for the card buttons, as the design draws them over the card fill.
extension Palette {
    internal var askBlue: Color { dark ? .hex(0x8ab4f8) : .hex(0x4a86e8) }
    internal var askRed: Color { dark ? .hex(0xc87368) : .hex(0xb3443a) }
    internal var askGreen: Color { dark ? .hex(0x7ea372) : .hex(0x4e8a43) }
    internal var askAmber: Color { dark ? .hex(0xc4a06c) : .hex(0x9a7337) }
    internal var askTeal: Color { dark ? .hex(0x6aa3a6) : .hex(0x3a7f83) }
}
