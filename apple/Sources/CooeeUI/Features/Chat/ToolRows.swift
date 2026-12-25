// The steps a bot took, as one quiet line until opened. A failed step says so even while folded.
import CooeeFFI
import SwiftUI

struct ToolGroupView: View {
    @Environment(\.look) private var look
    @Environment(\.accessibilityReduceMotion) private var reduced
    let lines: [ToolLine]
    @State private var open = false

    var body: some View {
        let failed = lines.contains { $0.status == .failed }
        VStack(alignment: .leading, spacing: 8) {
            Button { withAnimation(reduced ? nil : .snappy) { open.toggle() } } label: {
                HStack(spacing: 7) {
                    Image(systemName: open ? "chevron.down" : "chevron.right").font(.system(size: 11, weight: .semibold))
                    Text(lines.count == 1 ? "1 step" : "\(lines.count) steps").ui(14, .regular, look)
                    if failed { Text("· Failed").ui(14, .regular, look).foregroundStyle(look.palette.red) }
                }
                .foregroundStyle(look.palette.mute)
                .padding(.vertical, 6).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? "Expanded" : "Collapsed")
            if open {
                ForEach(lines) { step($0) }
            }
        }
        .padding(.horizontal, 6)
    }

    private func step(_ line: ToolLine) -> some View {
        let failed = line.status == .failed
        return HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: failed ? "xmark" : line.kind.symbol).font(.system(size: 12, weight: .medium)).frame(width: 18)
            Text([line.kind.word, line.subject].filter { !$0.isEmpty }.joined(separator: " "))
                .ui(14, .regular, look).lineLimit(2)
        }
        .foregroundStyle(failed ? look.palette.red : look.palette.mute)
        .accessibilityElement(children: .combine)
    }
}
