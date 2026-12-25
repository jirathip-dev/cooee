import CooeeFFI
import SwiftUI

/// A new chat's first message.
internal struct NewChatSheet: View {
    @Environment(\.look) private var look
    let app: AppModel
    let persona: PersonaCard
    @State private var text = ""
    @State private var sending = false
    @State private var failure: String?
    @State private var randomId = randomID()

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(spacing: 18) {
            PortraitView(bird: persona.bird, height: 88, interactive: true)
            Text(persona.name).ui(20, .semibold, look).foregroundStyle(look.palette.foreground)
            HStack(spacing: 10) {
                TextField("Message \(persona.name)", text: $text, axis: .vertical)
                    .textFieldStyle(.plain).ui(17, .regular, look)
                    .padding(.horizontal, 18).padding(.vertical, 11)
                    .surface(look, radius: 22, interactive: true)
                    .onSubmit(start)
                Button(action: start) {
                    Image(systemName: "arrow.up").font(.system(size: 19, weight: .bold)).foregroundStyle(.black)
                        .frame(width: 44, height: 44).background(look.palette.lead, in: .circle)
                }
                .buttonStyle(.plain)
                .disabled(trimmed.isEmpty || sending)
                .accessibilityLabel("Send")
            }
            if let failure {
                Text(failure).ui(13, .regular, look).foregroundStyle(look.palette.red).lineLimit(2)
            }
        }
        .padding(24)
        .presentationDetents([.medium])
        .background(Backdrop())
    }

    private func start() {
        let first = trimmed
        guard !first.isEmpty, !sending else { return }
        sending = true
        failure = nil
        Task {
            let started = await app.start(with: persona, saying: first, randomId: randomId, deferOpen: true)
            sending = false
            if !started {
                failure = app.problem ?? "Couldn't start chat."
            }
        }
    }
}
