import CooeeFFI
import SwiftUI

/// One row of the chat, whatever it holds.
struct ChatRowView: View {
    let chat: ChatModel
    let row: ChatRow

    var body: some View {
        switch row {
        case .day(_, let text), .note(_, let text): NoteRow(text: text)
        case .you(let mark, let text, let files):
            YouBubble(
                text: text, files: files, mark: mark, voiceNote: chat.voiceNote, threadId: chat.id,
                service: chat.service)
        case .speaker(_, let seat): SpeakerRow(seat: seat)
        case .reply(_, let parts): ReplyBubbles(parts: parts)
        case .tools(_, let lines): ToolGroupView(lines: lines)
        case .card(let id, let card): cardView(id, card)
        case .ask(let ask):
            switch ask.item.body {
            case .card(_, let line?): FoldedLine(line: line)
            case .card(let card, nil): cardView(ask.item.id, card, in: ask.session)
            case .note(let text): NoteRow(text: text)
            default: EmptyView()
            }
        case .folded(_, let line): FoldedLine(line: line)
        case .failed(let failure):
            FailureCard(failure: failure) {
                Task { await chat.retry() }
            } use: { account in
                guard let item = failure.item else { return }
                Task { await chat.answer(item, account, title: "") }
            }
        }
    }

    @ViewBuilder private func cardView(_ id: UInt64, _ card: CardView, in thread: String? = nil) -> some View {
        let act = { (answer: CardAnswer) in _ = Task { await chat.act(id, answer, in: thread) } }
        switch card {
        case .prose, .table: EmptyView()
        case .ask(let ask):
            AskCardView(ask: ask) { option, value in
                Task { await chat.answer(id, option, title: ask.title, value: value, in: thread) }
            }
        case .choice(let question, let options, let recommended, let other):
            ChoiceCard(question: question, options: options, recommended: recommended, other: other, answer: act)
        case .chart(let title, let kind, let x, let series): ChartCard(title: title, kind: kind, x: x, series: series)
        case .form(let title, let fields, let submit):
            FormCard(title: title, fields: fields, submit: submit, answer: act)
        }
    }
}
