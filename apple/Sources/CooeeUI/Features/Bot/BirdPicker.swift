import CooeeFFI
import SwiftUI

/// The five birds, and the four colours of the one picked, each on the real bird.
struct BirdPicker: View {
    @Environment(\.look) private var look
    let bot: BotEditor

    var body: some View {
        let shown = bot.birds
        VStack(spacing: 8) {
            if shown.birds.count > 1 {
                HStack(spacing: 8) {
                    ForEach(shown.birds, id: \.name) { bird in
                        cell(bird) { BirdView(bird: bird.bird, size: 50, cached: true).padding(6) }
                    }
                }
            }
            if !shown.colors.isEmpty {
                HStack(alignment: .top, spacing: 8) {
                    ForEach(shown.colors, id: \.color) { bird in
                        cell(bird) {
                            VStack(spacing: 0) {
                                BirdView(bird: bird.bird, size: 44, cached: true)
                                Text(bird.color).ui(12, .regular, look)
                                    .foregroundStyle(bird.picked ? look.palette.foreground : look.palette.mute)
                                    .multilineTextAlignment(.center).lineLimit(2, reservesSpace: true)
                            }
                            .padding(.bottom, 5)
                            .frame(maxWidth: .infinity)
                        }
                    }
                }
            }
            if let keeps = shown.keeps {
                Text(keeps).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
        }
        .frame(maxWidth: .infinity)
    }

    private func cell<Face: View>(_ bird: BirdChoice, @ViewBuilder face: () -> Face) -> some View {
        Button { bot.draft.avatar = bird.avatar } label: {
            face()
                .background(bird.picked ? look.palette.card : .clear, in: .rect(cornerRadius: 18))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(bird.name), \(bird.color)")
        .accessibilityAddTraits(bird.picked ? [.isButton, .isSelected] : .isButton)
    }
}
