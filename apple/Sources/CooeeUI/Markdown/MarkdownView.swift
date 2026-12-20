// A reply drawn block by block (#245): 16 pt text that keeps its line breaks, chat-sized headings, lists with task
// marks (done items mute, never struck), quotes with the lead bar, tables, code with Copy, rules.
import SwiftUI

public struct MarkdownView: View {
    @Environment(\.look) private var look
    public let text: String
    /// Draws the streaming caret after the last block.
    public var streaming = false

    public init(text: String, streaming: Bool = false) {
        self.text = text
        self.streaming = streaming
    }

    public var body: some View {
        let blocks = Markdown.blocks(text + (streaming ? "▍" : ""))
        VStack(alignment: .leading, spacing: 10) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { _, block in
                BlockView(block: block)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

internal struct BlockView: View {
    @Environment(\.look) private var look
    let block: MarkBlock

    var body: some View {
        switch block {
        case .paragraph(let text): InlineText(text: text, size: look.mode == .terminal ? 14.5 : 16)
        case .heading(let level, let text): heading(level, text)
        case .list(let items): ListBlockView(items: items)
        case .quote(let text): quote(text)
        case .code(let lang, let text): CodeBlockView(lang: lang, code: text)
        case .table(let table): TableBlockView(table: table)
        case .rule: Rectangle().fill(look.palette.edge).frame(height: 1).padding(.vertical, 4)
        }
    }

    @ViewBuilder private func heading(_ level: Int, _ text: String) -> some View {
        let (size, weight, color): (CGFloat, Font.Weight, Color) =
            switch level {
            case 1: (21, .bold, look.palette.foreground)
            case 2: (18, .semibold, look.palette.lead)
            default: (16, .semibold, look.palette.mute)
            }
        if look.mode == .terminal {
            let marks = Text(String(repeating: "#", count: level) + " ").foregroundStyle(look.palette.mute)
            let title = Text(text).bold().foregroundStyle(look.palette.lead)
            Text("\(marks)\(title)").ui(14.5, .regular, look)
        } else {
            Text(Inline.attributed(text)).ui(size, weight, look).foregroundStyle(color)
                .fontDesign(look.mode == .scene ? .serif : .default)
        }
    }

    private func quote(_ text: String) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Rectangle().fill(look.mode == .terminal ? look.palette.mute : look.palette.lead)
                .frame(width: look.mode == .terminal ? 2 : 3)
            InlineText(text: text, size: 16).foregroundStyle(look.palette.mute)
        }
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// Inline markdown with links in the link colour and code as a tinted mono chip.
internal struct InlineText: View {
    @Environment(\.look) private var look
    let text: String
    let size: CGFloat

    var body: some View {
        Text(styled).ui(size, .regular, look).foregroundStyle(look.palette.foreground)
            .tint(look.palette.link)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
    }

    private var styled: AttributedString {
        var out = Inline.attributed(text)
        for run in out.runs where run.inlinePresentationIntent?.contains(.code) == true {
            out[run.range].font = .system(size: size * 0.94, design: .monospaced)
            out[run.range].foregroundColor = look.mode == .terminal ? look.palette.cyan : look.palette.lead
            if look.mode != .terminal { out[run.range].backgroundColor = look.palette.lead.opacity(0.12) }
        }
        for run in out.runs where run.link != nil {
            out[run.range].foregroundColor = look.palette.link
            out[run.range].underlineStyle = look.mode == .modern ? nil : .single
        }
        return out
    }
}

internal struct ListBlockView: View {
    @Environment(\.look) private var look
    let items: [MarkItem]

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    mark(item).frame(minWidth: 18, alignment: .trailing)
                    InlineText(text: item.text, size: 16)
                        .foregroundStyle(item.done == true ? look.palette.mute : look.palette.foreground)
                        .opacity(item.done == true ? 0.7 : 1)
                }
                .padding(.leading, CGFloat(item.level) * 22)
            }
        }
    }

    @ViewBuilder private func mark(_ item: MarkItem) -> some View {
        if let done = item.done {
            if look.mode == .terminal {
                Text(done ? "[x]" : "[ ]").ui(14.5, .regular, look)
                    .foregroundStyle(done ? look.palette.green : look.palette.mute)
            } else {
                Image(systemName: done ? "checkmark.circle.fill" : "circle")
                    .foregroundStyle(done ? look.palette.green : look.palette.mute)
            }
        } else if let n = item.ordinal {
            Text("\(n).").ui(16, .regular, look).foregroundStyle(look.palette.mute)
        } else {
            let bullet = look.mode == .terminal ? "-" : ["•", "◦", "▪︎"][min(item.level, 2)]
            Text(bullet).ui(16, .bold, look).foregroundStyle(look.palette.lead)
        }
    }
}
