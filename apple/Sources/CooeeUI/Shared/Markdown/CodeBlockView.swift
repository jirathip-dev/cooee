// A code block (#245 `CodeView`): the language left and Copy right in its header, syntax colours, lines that never
// wrap and scroll sideways.
import SwiftUI

#if os(iOS)
    import UIKit
#else
    import AppKit
#endif

internal struct CodeBlockView: View {
    @Environment(\.look) private var look
    let lang: String
    let code: String
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            Rectangle().fill(look.palette.edge).frame(height: 1)
            if look.still {
                lines.frame(maxWidth: .infinity, alignment: .leading).clipped()
            } else {
                ScrollView(.horizontal) { lines }.scrollIndicators(.hidden)
            }
        }
        .background(look.palette.background, in: .rect(cornerRadius: 12))
        .sensoryFeedback(.success, trigger: copied) { _, now in now }
        .task(id: copied) {
            guard copied, (try? await Task.sleep(for: .seconds(2))) != nil else { return }
            copied = false
        }
    }

    private var lines: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(code.components(separatedBy: "\n").enumerated()), id: \.offset) { _, line in
                Text(colored(line)).font(.system(size: 13.5, design: .monospaced)).fixedSize()
            }
        }
        .padding(12)
    }

    private var header: some View {
        HStack {
            Text(lang).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            Spacer()
            Button(copied ? "Copied" : "Copy") { copy() }
                .buttonStyle(.plain)
                .ui(13, .medium, look)
                .foregroundStyle(look.palette.mute)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
    }

    private func colored(_ line: String) -> AttributedString {
        var out = AttributedString()
        for (token, text) in Syntax.tokens(line) {
            var run = AttributedString(text)
            run.foregroundColor = color(token)
            out += run
        }
        return out
    }

    private func color(_ token: CodeToken) -> Color {
        let p = look.palette
        return switch token {
        case .plain: p.foreground
        case .keyword: Color.hex(p.dark ? 0xbf5af2 : 0x8944ab)
        case .string: p.green
        case .number: p.amber
        case .type: Color.hex(p.dark ? 0x64d2ff : 0x0071a4)
        case .call: p.link
        case .comment: p.mute
        }
    }

    private func copy() {
        #if os(iOS)
            UIPasteboard.general.string = code
        #else
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(code, forType: .string)
        #endif
        copied = true
    }
}

/// A table: quiet column names, a line over each row, and the full width when it fits. A wide one scrolls sideways.
internal struct TableBlockView: View {
    @Environment(\.look) private var look
    let table: MarkTable

    var body: some View {
        ViewThatFits(in: .horizontal) {
            grid(wide: true)
            if look.still {
                grid(wide: false).frame(maxWidth: .infinity, alignment: .leading).clipped()
            } else {
                ScrollView(.horizontal) { grid(wide: false) }.scrollIndicators(.hidden)
            }
        }
    }

    private func grid(wide: Bool) -> some View {
        Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 0) {
            row(table.header, head: true, wide: wide)
            ForEach(Array(table.rows.enumerated()), id: \.offset) { _, cells in
                Rectangle().fill(look.palette.edge).frame(height: 1).gridCellUnsizedAxes(.horizontal)
                row(cells, head: false, wide: wide)
            }
        }
    }

    private func row(_ cells: [String], head: Bool, wide: Bool) -> some View {
        GridRow {
            ForEach(Array(cells.enumerated()), id: \.offset) { column, cell in
                let side: Alignment = table.trailing.contains(column) ? .trailing : .leading
                Text(Inline.attributed(cell))
                    .ui(head ? 13 : 15, .regular, look)
                    .foregroundStyle(head ? look.palette.mute : look.palette.foreground)
                    .fixedSize()
                    .frame(maxWidth: wide ? .infinity : nil, alignment: side)
                    .gridColumnAlignment(side.horizontal)
                    .padding(.vertical, 8)
            }
        }
    }
}
