// The card of one sign-in: what to do now, the code to type in or the field to paste one, and how it failed.
import CooeeFFI
import SwiftUI

struct SignInCard: View {
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL
    @Bindable var model: SignInsModel
    let card: SignInsModel.Card

    private var screen: LoginScreen { card.screen }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text(screen.title).ui(16, .semibold, look).foregroundStyle(look.palette.foreground)
                    .accessibilityAddTraits(.isHeader)
                Spacer()
                Button { Task { await model.cancel() } } label: {
                    Text(card.over ? "Close" : "Cancel").ui(15, .semibold, look)
                        .foregroundStyle(look.palette.link)
                        .padding(12).contentShape(.rect)
                }
                .buttonStyle(.plain).padding(-12).disabled(card.busy)
            }
            if !screen.says.isEmpty {
                Text(screen.says).ui(15, .regular, look).foregroundStyle(look.palette.mute)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ForEach(card.wrong, id: \.self) { why in
                SignInProblem(text: why).padding(.top, 4)
            }
            action
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(look.palette.card, in: .rect(cornerRadius: 18))
    }

    @ViewBuilder private var action: some View {
        switch screen.step {
        case .enterCode:
            if let code = screen.code {
                Text(code).font(.system(size: 24, weight: .semibold, design: .monospaced)).tracking(3)
                    .foregroundStyle(look.palette.foreground)
                    .lineLimit(1).minimumScaleFactor(0.6)
                    .padding(.horizontal, 16).padding(.vertical, 7)
                    .background(look.palette.background, in: .rect(cornerRadius: 11))
                    .padding(.top, 12)
                Wrap(gap: 10) {
                    CardButton(label: card.copied ? "Copied" : "Copy") {
                        Clipboard.put(code)
                        model.copied()
                    }
                    openPage
                }
                .padding(.top, 10)
            }
        case .pasteCode, .pasteAddress:
            openPage.padding(.vertical, 12)
            field
        case .failed, .unclear:
            CardButton(label: "Try again", strong: true) { Task { await model.again() } }
                .disabled(card.busy).padding(.top, 12)
        case .none, .starting, .checking, .done:
            EmptyView()
        }
    }

    @ViewBuilder private var openPage: some View {
        if let link = screen.link, let url = URL(string: link) {
            CardButton(label: "Open page", strong: true) { openURL(url) }
        }
    }

    private var field: some View {
        HStack(spacing: 10) {
            StillField(
                placeholder: screen.step == .pasteAddress ? "Paste the address" : "Paste the code",
                text: $model.answer, fontSize: 16, onSubmit: send
            )
            .autocorrectionDisabled()
            #if os(iOS)
                .textInputAutocapitalization(.never)
            #endif
            Button(action: pasteOrSend) {
                Text(model.answer.isEmpty ? "Paste" : "Send").ui(16, .semibold, look)
                    .foregroundStyle(look.palette.link)
                    .padding(.vertical, 12).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.vertical, -12)
        }
        .padding(.horizontal, 13).padding(.vertical, 10)
        .background(look.palette.background, in: .rect(cornerRadius: 12))
        .disabled(card.busy)
    }

    private func pasteOrSend() {
        if model.answer.isEmpty {
            model.answer = (Clipboard.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        }
        send()
    }

    private func send() {
        Task { await model.send() }
    }
}

/// The text the owner last copied.
@MainActor
private enum Clipboard {
    static var text: String? {
        #if os(iOS)
            UIPasteboard.general.string
        #else
            NSPasteboard.general.string(forType: .string)
        #endif
    }

    static func put(_ text: String) {
        #if os(iOS)
            UIPasteboard.general.string = text
        #else
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
        #endif
    }
}
