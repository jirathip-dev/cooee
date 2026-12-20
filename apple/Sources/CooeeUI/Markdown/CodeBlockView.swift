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
        .background(look.cardFill, in: .rect(cornerRadius: look.radius(14)))
        .overlay(RoundedRectangle(cornerRadius: look.radius(14)).strokeBorder(look.cardEdge, lineWidth: 1))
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
            Text(look.mode == .terminal ? "── \(lang)" : lang).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            Spacer()
            Button(copied ? "Copied" : (look.mode == .terminal ? "[copy]" : "Copy")) { copy() }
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

/// A markdown table (#245 `TableView`): the header tinted and semibold, row rules, numeric columns right-aligned,
/// natural widths that scroll sideways rather than wrap.
internal struct TableBlockView: View {
    @Environment(\.look) private var look
    let table: MarkTable

    var body: some View {
        if look.still {
            grid.frame(maxWidth: .infinity, alignment: .leading).clipped()
        } else {
            ScrollView(.horizontal) { grid }.scrollIndicators(.hidden)
        }
    }

    private var grid: some View {
        Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 0) {
            row(table.header, head: true)
            ForEach(Array(table.rows.enumerated()), id: \.offset) { _, cells in
                Divider().overlay(look.palette.edge)
                row(cells, head: false)
            }
        }
        .padding(.vertical, 4)
    }

    private func row(_ cells: [String], head: Bool) -> some View {
        GridRow {
            ForEach(Array(cells.enumerated()), id: \.offset) { column, cell in
                Text(Inline.attributed(cell))
                    .ui(15, head ? .semibold : .regular, look)
                    .foregroundStyle(head ? look.palette.lead : look.palette.foreground)
                    .fixedSize()
                    .gridColumnAlignment(table.trailing.contains(column) ? .trailing : .leading)
                    .padding(.vertical, 7)
            }
        }
    }
}
