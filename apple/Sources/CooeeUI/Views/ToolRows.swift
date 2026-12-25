// A run of steps stays quiet until opened. A failed step stays visible even when folded.
import CooeeFFI
import SwiftUI

internal struct ToolGroupView: View {
    @Environment(\.look) private var look
    let lines: [ToolLine]
    @State private var open = false
    @Environment(\.accessibilityReduceMotion) private var reduced

    var body: some View {
        if lines.count == 1, let only = lines.first {
            ToolRowView(line: only)
        } else if !lines.isEmpty {
            let failed = lines.contains { $0.status == .failed }
            VStack(alignment: .leading, spacing: 6) {
                Button { withAnimation(reduced ? nil : .snappy) { open.toggle() } } label: {
                    HStack(spacing: 7) {
                        Image(systemName: open ? "chevron.down" : "chevron.right")
                            .font(.system(size: 11, weight: .semibold))
                        Text("\(lines.count) steps").ui(14, .regular, look)
                        if failed { Text("· Failed").ui(14, .medium, look) }
                    }
                    .foregroundStyle(failed ? look.palette.red : look.palette.mute)
                    .frame(minHeight: 32).padding(.vertical, 6).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityValue(open ? "Expanded" : "Collapsed")
                if open {
                    ForEach(lines) { line in ToolRowView(line: line) }
                }
            }
        }
    }
}

internal struct ToolRowView: View {
    @Environment(\.look) private var look
    let line: ToolLine

    private var failed: Bool { line.status == .failed }

    var body: some View {
        HStack(spacing: 10) {
            icon
            if !line.kind.word.isEmpty {
                Text(line.kind.word).ui(15, .semibold, look).foregroundStyle(look.palette.foreground)
            }
            subject
            Spacer(minLength: 6)
            state
        }
        .padding(.horizontal, 14)
        .frame(minHeight: 40)
        .background(fill, in: .rect(cornerRadius: 10))
        .overlay {
            RoundedRectangle(cornerRadius: 10)
                .strokeBorder(look.palette.red, lineWidth: failed ? 1 : 0)
        }
        .accessibilityElement(children: .combine)
    }

    private var fill: Color {
        failed ? look.palette.red.opacity(0.12) : look.palette.card
    }

    private var icon: some View {
        Image(systemName: line.kind.symbol).font(.system(size: 14, weight: .medium))
            .foregroundStyle(look.palette.lead).frame(width: 20)
    }

    @ViewBuilder private var subject: some View {
        let plain = line.kind == .other
        Text(line.subject)
            .font(.system(size: 14.5, design: plain ? .default : .monospaced))
            .foregroundStyle(plain ? look.palette.foreground : look.palette.mute)
            .lineLimit(1)
            .truncationMode([.read, .edit, .search].contains(line.kind) ? .head : .tail)
    }

    @ViewBuilder private var state: some View {
        switch line.status {
        case .running:
            HStack(spacing: 6) {
                Text("running").ui(14, .medium, look).foregroundStyle(look.palette.cyan)
                Circle().strokeBorder(look.palette.cyan, style: StrokeStyle(lineWidth: 1.5, dash: [2, 2]))
                    .frame(width: 16, height: 16)
            }
        case .done:
            Image(systemName: "checkmark.circle.fill").foregroundStyle(.white, look.palette.green)
                .accessibilityLabel("done")
        case .failed:
            HStack(spacing: 6) {
                Text("failed").ui(14, .medium, look).foregroundStyle(look.palette.red)
                Image(systemName: "xmark.circle.fill").foregroundStyle(.white, look.palette.red)
            }
        }
    }
}
