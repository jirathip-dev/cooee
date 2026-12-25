// A bot's own cards: a question with choices, a form and a chart.
import Charts
import CooeeFFI
import SwiftUI

struct ChoiceCard: View {
    @Environment(\.look) private var look
    let question: String
    let options: [CardOption]
    let recommended: String?
    let other: String?
    let answer: (CardAnswer) -> Void
    @State private var typed = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(question).ui(16, .regular, look).foregroundStyle(look.palette.foreground)
                .bubble(look.palette.card, joined: false, true)
            Wrap {
                ForEach(options, id: \.value) { option in
                    CardButton(label: option.label, strong: option.value == recommended) {
                        answer(.choice(value: option.value))
                    }
                }
            }
            if let other {
                CardField(label: other, text: $typed)
                    .onSubmit {
                        let said = typed.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !said.isEmpty { answer(.other(text: said)) }
                    }
                    .background(look.palette.card, in: .rect(cornerRadius: 12))
            }
        }
        .frame(maxWidth: 480, alignment: .leading)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A text field in a card, or its picture in a still render.
private struct CardField: View {
    @Environment(\.look) private var look
    let label: String
    @Binding var text: String

    var body: some View {
        Group {
            if look.still {
                Text(label).foregroundStyle(look.palette.mute)
            } else {
                TextField(label, text: $text).textFieldStyle(.plain).submitLabel(.send)
            }
        }
        .ui(15, .regular, look)
        .padding(.horizontal, 12).padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct FormCard: View {
    @Environment(\.look) private var look
    let title: String
    let fields: [FormField]
    let submit: String
    let answer: (CardAnswer) -> Void
    @State private var typed: [String: String] = [:]
    @State private var on: [String: Bool] = [:]

    var body: some View {
        CardFrame(title: title) {
            ForEach(fields, id: \.name) { field in
                if field.toggle {
                    Toggle(field.label, isOn: Binding { on[field.name] ?? false } set: { on[field.name] = $0 })
                        .ui(15, .regular, look).foregroundStyle(look.palette.foreground)
                } else {
                    Text(field.label).ui(13, .regular, look).foregroundStyle(look.palette.mute)
                    if field.options.isEmpty {
                        CardField(label: field.placeholder, text: Binding { typed[field.name] ?? "" } set: { typed[field.name] = $0 })
                            .background(look.palette.background, in: .rect(cornerRadius: 10))
                    } else {
                        Wrap {
                            ForEach(field.options, id: \.self) { option in
                                CardButton(label: option, strong: typed[field.name] == option) {
                                    typed[field.name] = option
                                }
                            }
                        }
                    }
                }
            }
            CardButton(label: submit, strong: true) {
                let switches = fields.filter(\.toggle).map { ($0.name, on[$0.name] ?? false) }
                answer(.form(typed: typed, on: Dictionary(switches) { first, _ in first }))
            }
        }
    }
}

struct ChartCard: View {
    @Environment(\.look) private var look
    @Environment(\.bubble) private var bubble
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
        CardFrame(title: title) {
            Chart(points) { point in
                switch kind {
                case .bar: BarMark(x: .value("x", point.x), y: .value(point.series, point.value))
                case .line: LineMark(x: .value("x", point.x), y: .value(point.series, point.value))
                case .pie: SectorMark(angle: .value(point.series, point.value))
                }
            }
            .foregroundStyle(bubble ?? look.palette.foreground)
            .frame(height: 180)
        }
    }
}
