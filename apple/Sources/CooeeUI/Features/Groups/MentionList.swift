import CooeeFFI
import SwiftUI

/// The bots to pick after @.
struct MentionList: View {
    @Environment(\.look) private var look
    let bots: [Seated]
    let pick: (Seated) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(bots.enumerated()), id: \.element.id) { index, bot in
                Button { pick(bot) } label: { row(bot, first: index == 0) }.buttonStyle(.plain)
            }
            Hairline(inset: 0).padding(.top, 4)
            Text("Name a bot and only it answers. Name nobody and they answer in turn.")
                .ui(13, .regular, look).foregroundStyle(look.palette.mute)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 12).padding(.vertical, 9)
        }
        .padding(6)
        .surface(look, radius: 22)
    }

    private func row(_ bot: Seated, first: Bool) -> some View {
        HStack(spacing: 10) {
            PortraitView(bird: bot.bird, height: 26, still: true)
            Text(bot.name).ui(16, .semibold, look).foregroundStyle(look.palette.foreground).fixedSize()
            Text(bot.job).ui(14, .regular, look).foregroundStyle(look.palette.mute)
            Spacer(minLength: 0)
        }
        .lineLimit(1)
        .padding(.horizontal, 12).padding(.vertical, 9)
        .frame(minHeight: 44)
        .background(first ? look.palette.card : .clear, in: .rect(cornerRadius: 14))
        .contentShape(.rect)
    }
}
