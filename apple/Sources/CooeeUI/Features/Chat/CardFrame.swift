// What every card is made of: the grey frame, its buttons, and the line it folds to once answered.
import CooeeFFI
import SwiftUI

struct CardFrame<Content: View>: View {
    @Environment(\.look) private var look
    let title: String
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !title.isEmpty {
                Text(title).ui(16, .semibold, look).foregroundStyle(look.palette.foreground)
            }
            content
        }
        .padding(14)
        .frame(maxWidth: 480, alignment: .leading)
        .background(look.palette.card, in: .rect(cornerRadius: 18))
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A card's button. The strong one is the answer it suggests.
struct CardButton: View {
    @Environment(\.look) private var look
    let label: String
    var strong = false
    var faceId = false
    /// The label's colour, when it isn't the usual one.
    var tint: Color?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                if faceId { Image(systemName: "faceid") }
                Text(label).multilineTextAlignment(.leading)
            }
            .ui(15, .semibold, look)
            .foregroundStyle(tint ?? (strong ? look.palette.background : look.palette.foreground))
            .padding(.horizontal, 16).padding(.vertical, 8)
            .frame(minHeight: 36)
            .background(strong ? look.palette.foreground : look.palette.raised, in: .rect(cornerRadius: 18))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

/// Buttons in a row that wraps when it runs out of room.
struct Wrap: Layout {
    var gap: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Void) -> CGSize {
        let spots = place(subviews, in: proposal.width ?? .infinity)
        return CGSize(width: spots.map(\.maxX).max() ?? 0, height: spots.map(\.maxY).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Void) {
        for (view, spot) in zip(subviews, place(subviews, in: bounds.width)) {
            view.place(at: CGPoint(x: bounds.minX + spot.minX, y: bounds.minY + spot.minY), proposal: .init(spot.size))
        }
    }

    private func place(_ subviews: Subviews, in width: CGFloat) -> [CGRect] {
        var at = CGPoint.zero
        var row: CGFloat = 0
        return subviews.map { view in
            let size = view.sizeThatFits(.init(width: width, height: nil))
            if at.x > 0, at.x + size.width > width {
                at = CGPoint(x: 0, y: at.y + row + gap)
                row = 0
            }
            defer {
                at.x += size.width + gap
                row = max(row, size.height)
            }
            return CGRect(origin: at, size: size)
        }
    }
}

struct FoldedLine: View {
    @Environment(\.look) private var look
    let line: Folded

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: line.ending == .done ? "checkmark" : "xmark").font(.system(size: 13, weight: .medium))
            Text(line.text).ui(14, .regular, look).lineLimit(1)
        }
        .foregroundStyle(line.ending == .failed ? look.palette.red : look.palette.mute)
        .padding(.horizontal, 6)
        .accessibilityElement(children: .combine)
    }
}

/// A reply that failed: why, then the ways to go on.
struct FailureCard: View {
    @Environment(\.look) private var look
    let failure: ChatFailure
    let retry: () -> Void
    let use: (AskOption) -> Void

    var body: some View {
        CardFrame(title: "") {
            Text("\(Text("Couldn’t reply.").fontWeight(.semibold)) \(failure.why)")
                .ui(16, .regular, look).foregroundStyle(look.palette.foreground)
                .fixedSize(horizontal: false, vertical: true)
            Wrap {
                CardButton(label: "Retry", strong: true, action: retry)
                ForEach(failure.accounts, id: \.id) { account in
                    CardButton(label: "Use \(account.label)") { use(account) }
                }
            }
        }
    }
}
