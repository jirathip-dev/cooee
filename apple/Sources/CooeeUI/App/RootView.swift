// The app's root: Sessions -> Chat on iPhone (with Persona Panel as a full-height sheet);
// Sessions -> Chat -> optional 360-pt Persona Panel column on iPad and Mac (`list · chat · panel`).
// Also hosts Settings v2, and Pairing overlays.
import CooeeFFI
import SwiftUI

public struct RootView: View {
    @Environment(\.colorScheme) private var scheme
    @AppStorage("cooee.appearance") private var appearance = ""
    @State private var wideInspector = false
    @Environment(\.horizontalSizeClass) private var width
    @Bindable var app: AppModel
    var still = false

    private enum PanelNext {
        case newChat(PersonaCard)
        case settings(SettingsSection)
    }

    @State private var pendingAfterPanel: PanelNext?
    @State private var openPairingAfterSettings = false

    public init(app: AppModel, still: Bool = false) {
        self.app = app
        self.still = still
    }

    private var preferred: ColorScheme? { AppAppearance(rawValue: appearance)?.scheme }
    private var look: Look {
        Look(palette: .cooee(still ? scheme : preferred ?? scheme), still: still)
    }

    private func roster(_ chat: ChatModel) -> ChatRoster {
        ChatRoster(row: app.sessions.rows.first { $0.id == chat.id })
    }

    public var body: some View {
        Group {
            if width == .compact {
                compactLayout
            } else if still {
                stillWideLayout
            } else {
                wideLayout
            }
        }
        .environment(\.look, look)
        .preferredColorScheme(still ? nil : preferred)
        .tint(look.palette.foreground)
        .sheet(item: $app.newChat, onDismiss: app.openPendingChat) { persona in
            NewChatSheet(app: app, persona: persona).environment(\.look, look)
        }
        .sheet(isPresented: $app.showNewGroup, onDismiss: app.openPendingChat) {
            NewGroupSheet(app: app).environment(\.look, look)
        }
        .sheet(isPresented: $app.showSettings, onDismiss: runPendingAfterSettings) {
            SettingsView(
                app: app,
                settings: app.settings,
                initial: app.settingsSection,
                onPairAnother: {
                    openPairingAfterSettings = true
                    app.showSettings = false
                }
            )
            .environment(\.look, look)
        }
        .sheet(isPresented: $app.showPairing, onDismiss: app.clearPairingModel) {
            if let pairing = app.pairingModel {
                PairingView(model: pairing)
                    .environment(\.look, look)
            }
        }
        .modifier(SearchShortcuts(app: app, wide: width != .compact, look: look))
        .feels(app.felt)
        .onOpenURL { SurfaceRouter.open($0) }
        .task { await app.start() }
        .task {
            for await route in SurfaceRouter.stream() {
                await app.handleRoute(route)
            }
        }
    }

    private var compactPanelPresented: Binding<Bool> {
        Binding(
            get: { app.showPanel && app.chat?.hasPanel == true },
            set: { app.showPanel = $0 }
        )
    }

    private var compactLayout: some View {
        NavigationStack {
            SessionsView(app: app)
                .navigationDestination(item: $app.chat) { chat in
                    ChatView(
                        chat: chat,
                        back: { app.chat = nil },
                        newChat: newChat,
                        openPanel: !chat.hasPanel ? nil : { app.showPanel = true },
                        panelOpen: app.showPanel
                    )
                    .environment(\.chatRoster, roster(chat))
                    .barless()
                    .swipesBack()
                }
                .barless()
        }
        .sheet(isPresented: compactPanelPresented, onDismiss: runPendingAfterPanel) {
            if let chat = app.chat { panel(chat).environment(\.look, look) }
        }
    }

    private var stillWideLayout: some View {
        HStack(spacing: 0) {
            SessionsView(app: app).frame(width: 360)
            Rectangle().fill(look.palette.edge).frame(width: 1)
            detailWithPanel
        }
    }

    private var wideLayout: some View {
        NavigationSplitView {
            SessionsView(app: app)
                .environment(\.horizontalSizeClass, .regular)
                .navigationSplitViewColumnWidth(min: 240, ideal: 294, max: 360)
        } detail: {
            detailWithPanel
        }
    }

    @ViewBuilder private var detailWithPanel: some View {
        if let hit = app.search.visit {
            HistoryReader(app: app, hit: hit).id(hit)
        } else if let chat = app.chat {
            HStack(spacing: 0) {
                ChatView(
                    chat: chat,
                    newChat: newChat,
                    openPanel: !chat.hasPanel ? nil : { app.showPanel.toggle() },
                    panelOpen: app.showPanel
                )
                .environment(\.chatRoster, roster(chat))
                .id(chat.id)
                if (wideInspector || still), app.showPanel, chat.hasPanel {
                    Rectangle().fill(look.palette.edge).frame(width: 1)
                    panel(chat).frame(width: 360)
                }
            }
            .onGeometryChange(for: Bool.self) { $0.size.width >= 780 } action: { wideInspector = $0 }
            .sheet(isPresented: Binding(
                get: { !still && !wideInspector && app.showPanel && chat.hasPanel },
                set: { if !$0 && !wideInspector { app.showPanel = false } }
            ), onDismiss: runPendingAfterPanel) {
                panel(chat).environment(\.look, look)
            }
        } else {
            Backdrop()
        }
    }

    @ViewBuilder private func panel(_ chat: ChatModel) -> some View {
        let close = { app.showPanel = false }
        if chat.isGroup {
            GroupPanel(app: app, chat: chat, close: close).id(chat.id)
        } else if let persona = chat.persona {
            panelView(for: persona, threadId: chat.id, onClose: close)
        }
    }

    private func panelView(for persona: PersonaCard, threadId: String, onClose: @escaping () -> Void) -> some View {
        PersonaPanelView(
            model: app.panelModel(for: persona.id, threadId: threadId),
            service: app.panelService,
            onNewChat: { detail in
                let card = PersonaCard(
                    id: detail.id, name: detail.name, chief: detail.chief, pinned: detail.pinned,
                    bird: detail.bird, agent: detail.agent, model: detail.model, job: detail.character)
                finishPanel(then: .newChat(card))
            },
            onOpenSignIns: { finishPanel(then: .settings(.signins)) },
            onChanged: { Task { await app.refresh() } },
            onClose: onClose
        )
        .id(persona.id)
    }

    private func finishPanel(then next: PanelNext) {
        if (width == .compact || !wideInspector), app.showPanel {
            pendingAfterPanel = next
            app.showPanel = false
        } else {
            app.showPanel = false
            apply(next)
        }
    }

    private func runPendingAfterPanel() {
        guard let next = pendingAfterPanel else { return }
        pendingAfterPanel = nil
        apply(next)
    }

    private func runPendingAfterSettings() {
        guard openPairingAfterSettings else { return }
        openPairingAfterSettings = false
        app.showPairing = true
    }

    private func apply(_ next: PanelNext) {
        switch next {
        case .newChat(let card): app.newChat = card
        case .settings(let section): app.openSettings(section)
        }
    }

    private func newChat() {
        app.newChat = app.chat?.persona ?? app.sessions.personas.first
    }
}

extension PersonaCard: @retroactive Identifiable {}

extension ChatModel {
    /// It has one bot, or a group of them, to show a panel for.
    var hasPanel: Bool { persona != nil || isGroup }
}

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
