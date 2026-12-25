// Double-tap a message to react to it. What it was given sits on its lower edge; tap your own to take it back.
import CooeeFFI
import SwiftUI

extension EnvironmentValues {
    /// Gives an emoji to an item, or takes it back.
    @Entry var react: (UInt64, String, Bool) -> Void = { _, _, _ in }
}

extension View {
    @ViewBuilder func reactable(_ mark: Mark?, mine: Bool = false) -> some View {
        if let mark { modifier(Reactable(mark: mark, mine: mine)) } else { self }
    }
}

private struct Reactable: ViewModifier {
    private static let offered = ["👍", "❤️", "😂", "🎉", "👀"]
    @Environment(\.look) private var look
    @Environment(\.react) private var react
    @Environment(\.accessibilityReduceMotion) private var reduced
    let mark: Mark
    let mine: Bool
    @State private var picking = false

    func body(content: Content) -> some View {
        content
            .overlay(alignment: mine ? .bottomTrailing : .bottomLeading) { given }
            .padding(.bottom, mark.given.isEmpty ? 0 : 12)
            .animation(reduced ? nil : .bouncy(duration: 0.3), value: mark.given)
            .contentShape(.rect)
            .onTapGesture(count: 2) { picking = true }
            .popover(isPresented: $picking, attachmentAnchor: .rect(.bounds), arrowEdge: .bottom) {
                picker.presentationCompactAdaptation(.popover)
            }
            .accessibilityAction(named: "React") { picking = true }
    }

    private var picker: some View {
        HStack(spacing: 14) {
            ForEach(Self.offered, id: \.self) { emoji in
                Button {
                    picking = false
                    react(mark.item, emoji, !mark.given.contains(Reaction(emoji: emoji, own: true)))
                } label: {
                    Text(emoji).font(.system(size: 26)).frame(minWidth: 34, minHeight: 44)
                }
            }
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 16).padding(.vertical, 4)
    }

    @ViewBuilder private var given: some View {
        if !mark.given.isEmpty {
            HStack(spacing: 4) {
                ForEach(mark.given, id: \.emoji) { given in
                    Button { react(mark.item, given.emoji, !given.own) } label: {
                        Text(given.emoji).font(.system(size: 13))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(given.own ? "Take back \(given.emoji)" : "React \(given.emoji)")
                }
            }
            .padding(.horizontal, 8).padding(.vertical, 3)
            .background(look.palette.dark ? look.palette.raised : .white, in: .capsule)
            .shadow(color: .black.opacity(0.12), radius: 4, y: 1)
            .offset(x: mine ? -10 : 10, y: 12)
            .transition(.scale(scale: 0.4).combined(with: .opacity))
        }
    }
}
