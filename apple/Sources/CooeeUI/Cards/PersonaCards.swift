// A persona's own cards: a choice (recommended first), a table, a chart (Swift Charts), a form, and prose.
import Charts
import CooeeFFI
import SwiftUI

internal struct ChatCardView: View {
    let card: CardView
    let answer: (AskCard, AskOption, String?) -> Void

    var body: some View {
        switch card {
        case .prose(let markdown): MarkdownView(text: markdown)
        case .ask(let ask): AskCardView(ask: ask) { answer(ask, $0, $1) }
        case .choice(let question, let options, let recommended, let other, let answered):
            ChoiceCard(question: question, options: options, recommended: recommended, other: other, answered: answered)
        case .table(let title, let columns, let rows):
            CardFrame(accent: .clear, symbol: "", word: "", title: title) {
                TableBlockView(table: MarkTable(header: columns, trailing: [], rows: rows))
            }
        case .chart(let title, let kind, let x, let series): ChartCard(title: title, kind: kind, x: x, series: series)
        case .form(let title, let fields, let submit, let answered):
            FormCard(title: title, fields: fields, submit: submit, answered: answered)
        }
    }
}

/// A persona's choice. Its answer goes back through the server's card answer, which the HTTP API doesn't take yet,
/// so its buttons stay disabled until it does.
internal struct ChoiceCard: View {
    @Environment(\.look) private var look
    let question: String
    let options: [CardOption]
    let recommended: String?
    let other: String?
    let answered: String?

    private var ordered: [CardOption] {
        options.filter { $0.value == recommended } + options.filter { $0.value != recommended }
    }

    var body: some View {
        CardFrame(accent: look.palette.askBlue, symbol: "questionmark.bubble.fill", word: "choice", title: question) {
            if let answered {
                SettledLine(text: "✓ \(answered)")
            } else {
                VStack(spacing: 4) {
                    ForEach(ordered, id: \.value) { option in
                        if option.value == recommended {
                            FilledButton(label: "\(option.label) · recommended", tint: look.palette.askBlue) {}
                        } else {
                            TextButton(label: option.label, tint: look.palette.askBlue) {}
                        }
                    }
                    if let other { TextButton(label: other, tint: look.palette.mute) {} }
                }
                .disabled(true)
            }
        }
    }
}

internal struct ChartCard: View {
    @Environment(\.look) private var look
    let title: String
    let kind: ChartKind
    let x: [String]
    let series: [ChartSeries]

    private struct Point: Identifiable {
        let id: String
        let series: String
        let x: String
        let value: Double
    }

    private var points: [Point] {
        series.flatMap { s in
            zip(x, s.values).map { Point(id: s.name + $0, series: s.name, x: $0, value: $1) }
        }
    }

    var body: some View {
        CardFrame(accent: look.palette.lead, symbol: "chart.bar.fill", word: "chart", title: title) {
            Chart(points) { point in
                switch kind {
                case .bar: BarMark(x: .value("x", point.x), y: .value(point.series, point.value))
                case .line: LineMark(x: .value("x", point.x), y: .value(point.series, point.value))
                case .pie: SectorMark(angle: .value(point.series, point.value))
                }
            }
            .foregroundStyle(look.palette.lead)
            .frame(height: 180)
        }
    }
}

/// A persona's form: its fields and its submit button (disabled until the server takes card answers).
internal struct FormCard: View {
    @Environment(\.look) private var look
    let title: String
    let fields: [FormField]
    let submit: String
    let answered: String?
    @State private var text: [String: String] = [:]
    @State private var on: [String: Bool] = [:]

    var body: some View {
        CardFrame(accent: look.palette.askTeal, symbol: "list.bullet.rectangle", word: "form", title: title) {
            ForEach(fields, id: \.name) { field in
                if field.toggle {
                    Toggle(field.label, isOn: Binding(get: { on[field.name] ?? false }, set: { on[field.name] = $0 }))
                } else if !field.options.isEmpty {
                    Picker(field.label, selection: binding(field.name)) {
                        ForEach(field.options, id: \.self) { Text($0).tag($0) }
                    }
                } else {
                    TextField(field.label, text: binding(field.name), prompt: Text(field.placeholder))
                }
            }
            .ui(16, .regular, look)
            if let answered {
                SettledLine(text: "✓ \(answered)")
            } else {
                FilledButton(label: submit, tint: look.palette.askTeal) {}.disabled(true)
            }
        }
    }

    private func binding(_ name: String) -> Binding<String> {
        Binding(get: { text[name] ?? "" }, set: { text[name] = $0 })
    }
}
