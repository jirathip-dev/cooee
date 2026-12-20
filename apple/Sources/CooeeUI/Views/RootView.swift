// The app's root: Sessions then a chat on iPhone; Sessions as the sidebar beside the open chat on iPad and Mac
// (`docs/design/v1` sessions-1440, chat-1440). The look follows the system's dark or light and the chosen mode.
import CooeeFFI
import SwiftUI

public struct RootView: View {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.horizontalSizeClass) private var width
    @Bindable var app: AppModel
    var still = false

    public init(app: AppModel, still: Bool = false) {
        self.app = app
        self.still = still
    }

    private var look: Look { Look(palette: .cooee(scheme), mode: app.mode, still: still) }

    public var body: some View {
        Group {
            if width == .compact {
                NavigationStack {
                    SessionsView(app: app)
                        .navigationDestination(item: $app.chat) { chat in
                            ChatView(chat: chat, back: { app.chat = nil }, newChat: newChat)
                                .barless()
                        }
                        .barless()
                }
            } else if still {
                HStack(spacing: 0) {
                    SessionsView(app: app).frame(width: 360)
                    Rectangle().fill(look.palette.edge).frame(width: 1)
                    if let chat = app.chat {
                        ChatView(chat: chat, newChat: newChat).id(chat.id)
                    } else {
                        Backdrop()
                    }
                }
            } else {
                NavigationSplitView {
                    SessionsView(app: app).navigationSplitViewColumnWidth(min: 320, ideal: 380)
                } detail: {
                    if let chat = app.chat {
                        ChatView(chat: chat, newChat: newChat).id(chat.id)
                    } else {
                        Backdrop()
                    }
                }
            }
        }
        .environment(\.look, look)
        .tint(look.palette.lead)
        .sheet(item: $app.newChat) { persona in
            NewChatSheet(app: app, persona: persona).environment(\.look, look)
        }
        .task { await app.start() }
    }

    private func newChat() {
        app.newChat = app.chat?.persona ?? app.sessions.personas.first
    }
}

extension PersonaCard: @retroactive Identifiable {}

/// A new chat's first message.
internal struct NewChatSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let app: AppModel
    let persona: PersonaCard
    @State private var text = ""
    @State private var sending = false
    @State private var failure: String?

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(spacing: 18) {
            BirdView(bird: persona.bird, size: 88)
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
            let started = await app.start(with: persona, saying: first)
            sending = false
            if started {
                dismiss()
            } else {
                failure = app.problem ?? "Couldn't start chat."
            }
        }
    }
}

extension View {
    /// No navigation bar: the screens draw their own.
    @ViewBuilder internal func barless() -> some View {
        #if os(iOS)
            toolbarVisibility(.hidden, for: .navigationBar)
        #else
            self
        #endif
    }
}
