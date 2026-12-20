// Tool rows by kind of action (#533): the kind's icon and word, then its subject in mono (a path cut at its head,
// a command or URL at its tail), the state on the right: running (cyan word, dotted circle), done (green check),
// failed (red word and mark, red-edged row). A run of calls folds into one group: its header is the latest row
// with "N tools" and a chevron; open, the earlier rows follow indented. Scene draws the farm's row sprites.
import CooeeFFI
import SwiftUI

internal struct ToolGroupView: View {
    @Environment(\.look) private var look
    let lines: [ToolLine]
    @State private var open = false

    var body: some View {
        if lines.count == 1, let only = lines.first {
            ToolRowView(line: only)
        } else if let latest = lines.last {
            VStack(alignment: .leading, spacing: 8) {
                Button { withAnimation(.snappy) { open.toggle() } } label: {
                    HStack(spacing: 10) {
                        ToolRowView(line: latest)
                        Text(look.mode == .terminal ? "\(lines.count) [\(open ? "v" : ">")]" : "\(lines.count) tools")
                            .ui(14, .regular, look).foregroundStyle(look.palette.mute)
                        if look.mode != .terminal {
                            Image(systemName: open ? "chevron.down" : "chevron.right")
                                .font(.system(size: 12, weight: .semibold)).foregroundStyle(look.palette.mute)
                        }
                    }
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(lines.count) tools")
                if open {
                    ForEach(lines.dropLast().reversed()) { line in
                        ToolRowView(line: line).padding(.leading, 20)
                    }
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
            if look.mode == .terminal {
                Text(line.kind.ascii).ui(14, .semibold, look).foregroundStyle(look.palette.lead)
            } else if !line.kind.word.isEmpty {
                Text(line.kind.word).ui(15, .semibold, look).foregroundStyle(look.palette.foreground)
            }
            subject
            Spacer(minLength: 6)
            state
        }
        .padding(.horizontal, 14)
        .frame(minHeight: 40)
        .background(fill, in: .rect(cornerRadius: look.radius(10)))
        .overlay {
            RoundedRectangle(cornerRadius: look.radius(10))
                .strokeBorder(failed ? look.palette.red : edge, lineWidth: failed || look.mode != .modern ? 1 : 0)
        }
        .accessibilityElement(children: .combine)
    }

    private var fill: Color {
        failed ? look.palette.red.opacity(0.12) : (look.mode == .scene ? look.cardFill : look.palette.card)
    }

    private var edge: Color { look.mode == .scene ? look.cardEdge : look.palette.edge }

    @ViewBuilder private var icon: some View {
        switch look.mode {
        case .terminal: EmptyView()
        case .scene:
            SpriteImage(name: line.status.sprite ?? line.kind.sprite).frame(width: 22, height: 16)
        case .modern:
            Image(systemName: line.kind.symbol).font(.system(size: 14, weight: .medium))
                .foregroundStyle(look.palette.lead).frame(width: 20)
        }
    }

    @ViewBuilder private var subject: some View {
        let plain = line.kind == .other
        let text = look.mode == .terminal && line.kind == .run ? "$ " + line.subject : line.subject
        Text(text)
            .font(.system(size: 14.5, design: plain ? look.design : .monospaced))
            .foregroundStyle(plain ? look.palette.foreground : look.palette.mute)
            .lineLimit(1)
            .truncationMode([.read, .edit, .search].contains(line.kind) ? .head : .tail)
    }

    @ViewBuilder private var state: some View {
        switch (line.status, look.mode) {
        case (.running, .terminal): Text("[…]").ui(14, .regular, look).foregroundStyle(look.palette.cyan)
        case (.done, .terminal): Text("[ok]").ui(14, .regular, look).foregroundStyle(look.palette.green)
        case (.failed, .terminal): Text("[failed]").ui(14, .regular, look).foregroundStyle(look.palette.red)
        case (.running, _):
            HStack(spacing: 6) {
                Text("running").ui(14, .medium, look).foregroundStyle(look.palette.cyan)
                Circle().strokeBorder(look.palette.cyan, style: StrokeStyle(lineWidth: 1.5, dash: [2, 2]))
                    .frame(width: 16, height: 16)
            }
        case (.done, _):
            Image(systemName: "checkmark.circle.fill").foregroundStyle(.white, look.palette.green)
                .accessibilityLabel("done")
        case (.failed, _):
            HStack(spacing: 6) {
                Text("failed").ui(14, .medium, look).foregroundStyle(look.palette.red)
                Image(systemName: "xmark.circle.fill").foregroundStyle(.white, look.palette.red)
            }
        }
    }
}

/// One of the farm's row sprites (`assets/sprites/`), drawn pixel-sharp.
internal struct SpriteImage: View {
    let name: String

    var body: some View {
        if let url = Bundle.module.url(forResource: name, withExtension: "png", subdirectory: "Sprites"),
            let image = Self.load(url)
        {
            Image(decorative: image, scale: 1).resizable().interpolation(.none).aspectRatio(contentMode: .fit)
        }
    }

    private static func load(_ url: URL) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(source, 0, nil)
    }
}
