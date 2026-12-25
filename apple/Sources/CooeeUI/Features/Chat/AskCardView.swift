// A card waiting for the owner's yes or no: why, the exact command, then the buttons.
import CooeeFFI
import SwiftUI

struct AskCardView: View {
    @Environment(\.look) private var look
    let ask: AskCard
    let answer: (AskOption, String?) -> Void
    @State private var secret = ""

    var body: some View {
        CardFrame(title: ask.title) {
            ForEach(Array(ask.details.enumerated()), id: \.offset) { _, detail in line(detail) }
            if ask.secret {
                if look.still {
                    Text("Value").foregroundStyle(look.palette.mute).box(look)
                } else {
                    SecureField("Value", text: $secret).box(look)
                }
            }
            Wrap {
                ForEach(Array(ask.options.enumerated()), id: \.element.id) { index, option in
                    let sends = ask.secret && !option.refuses
                    CardButton(label: option.label, strong: index == 0, faceId: option.faceId) {
                        answer(option, sends ? secret : nil)
                    }
                    .disabled(sends && secret.isEmpty)
                }
            }
        }
    }

    @ViewBuilder private func line(_ detail: Detail) -> some View {
        switch detail {
        case .say(let text):
            Text(text).ui(15, .regular, look).foregroundStyle(look.palette.mute)
                .fixedSize(horizontal: false, vertical: true)
        case .code(let text):
            Text(text).font(.system(size: 13.5, design: .monospaced)).foregroundStyle(look.palette.foreground)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .box(look)
        }
    }
}

extension AskOption {
    fileprivate var refuses: Bool { kind.hasPrefix("reject") || id == "deny" }
}

extension View {
    /// A box inside a card: exact text, or a field to type in.
    func box(_ look: Look) -> some View {
        padding(.horizontal, 12).padding(.vertical, 10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(look.palette.background, in: .rect(cornerRadius: 10))
    }
}
