// Small buttons and status pills.
import SwiftUI

/// Pill action button: Liquid Glass, or a tinted fill when prominent.
internal struct ActionPill: View {
    @Environment(\.look) private var look
    let title: String
    var symbol: String?
    var tint: Color?
    var prominent = false
    var disabled = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 5) {
                if let symbol {
                    Image(systemName: symbol).font(.system(size: 13, weight: .semibold))
                }
                Text(title)
                    .ui(13, .semibold, look)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
            }
            .foregroundStyle(foregroundColor)
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .background { backgroundView }
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .opacity(disabled ? 0.45 : 1)
    }

    private var foregroundColor: Color {
        if prominent { return .white }
        return tint ?? look.palette.foreground
    }

    @ViewBuilder private var backgroundView: some View {
        let shape = RoundedRectangle(cornerRadius: 14)
        if prominent {
            shape.fill(tint ?? look.palette.lead)
        } else {
            Color.clear.surface(look, radius: 14, interactive: true)
        }
    }
}

/// Small tinted status pill (e.g. `default`, `This device`, `needs sign-in`, `maple`).
internal struct BadgePill: View {
    @Environment(\.look) private var look
    let text: String
    let tone: Color

    var body: some View {
        Text(text)
            .ui(11, .semibold, look)
            .lineLimit(1)
            .fixedSize(horizontal: true, vertical: false)
            .foregroundStyle(tone)
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background {
                Capsule().fill(tone.opacity(look.palette.dark ? 0.18 : 0.12))
            }
    }
}
