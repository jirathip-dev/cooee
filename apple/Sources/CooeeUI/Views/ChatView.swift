// A chat (#716 design, `docs/design/v1` chat-390): back, the 88 pt bird over its name pill, the chat's title, the
// rows (your messages, folded tool rows, markdown replies, cards, the streaming reply), then the working pill
// with its time and Stop, the queued messages, the kept unsent bubble, the chips and the composer.
import CooeeFFI
import SwiftUI

public struct ChatView: View {
    @Environment(\.look) private var look
    @Bindable var chat: ChatModel
    var back: (() -> Void)?
    var newChat: () -> Void = {}
    var openPanel: (() -> Void)?
    var panelOpen = false

    public init(
        chat: ChatModel,
        back: (() -> Void)? = nil,
        newChat: @escaping () -> Void = {},
        openPanel: (() -> Void)? = nil,
        panelOpen: Bool = false
    ) {
        self.chat = chat
        self.back = back
        self.newChat = newChat
        self.openPanel = openPanel
        self.panelOpen = panelOpen
    }

    public var body: some View {
        VStack(spacing: 0) {
            if chat.call.active && chat.call.minimized {
                CallBanner(call: chat.call, title: chat.persona?.name ?? chat.title)
                    .padding(.horizontal, 16)
                    .padding(.top, 8)
            }
            if look.still {
                Color.clear
                    .overlay(alignment: .top) { threadContent }
                    .clipped()
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        threadContent
                    }
                    .scrollIndicators(.hidden)
                    // A short chat sits under its header; a long one opens at, and follows, its end.
                    .defaultScrollAnchor(.top, for: .alignment)
                    .defaultScrollAnchor(.bottom, for: .initialOffset)
                    .defaultScrollAnchor(.bottom, for: .sizeChanges)
                    .onChange(of: chat.rows.count) { proxy.scrollTo("end", anchor: .bottom) }
                }
            }
            footer
        }
        .background(Backdrop())
        .modifier(CallCoverModifier(call: chat.call, persona: chat.persona, title: chat.title))
        .task { await chat.open() }
        .onDisappear { chat.close() }
    }

    private var threadContent: some View {
        VStack(alignment: .leading, spacing: 14) {
            ChatHeader(chat: chat, back: back, openPanel: openPanel, panelOpen: panelOpen)
            ForEach(chat.rows) { row in rowView(row).id(row.id) }
            if let pending = chat.pending { YouBubble(text: pending, files: []).opacity(0.6) }
            if let kept = chat.kept {
                KeptBubble(text: kept.text, files: kept.files.map(\.name)) { Task { await chat.resend() } }
            }
            Color.clear.frame(height: 1).id("end")
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
        .frame(maxWidth: 760)
        .frame(maxWidth: .infinity)
    }

    @ViewBuilder private func rowView(_ row: ChatRow) -> some View {
        switch row {
        case .you(_, let text, let files):
            YouBubble(
                text: text,
                files: files,
                voiceNote: chat.voiceNote,
                threadId: chat.id,
                service: chat.service
            )
        case .agent(_, let text): MarkdownView(text: text)
        case .streaming(let text): MarkdownView(text: text, streaming: true)
        case .tools(_, let lines): ToolGroupView(lines: lines)
        case .note(_, let text): if !text.isEmpty { NoteRow(text: text) }
        case .card(_, let card):
            ChatCardView(card: card) { ask, option, value in Task { await chat.answer(ask, option, value: value) } }
        }
    }

    private var footer: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let since = chat.workingSince, chat.turn.working {
                WorkingPill(since: since) { Task { await chat.stop() } }
            }
            ForEach(chat.queue, id: \.randomId) { queued in
                QueuedRow(
                    queued: queued,
                    canEdit: chat.canEdit(queued),
                    sendNow: { Task { await chat.sendNow(queued) } },
                    edit: { Task { await chat.edit(queued) } },
                    remove: { Task { await chat.remove(queued) } })
            }
            if let problem = chat.activeProblem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).lineLimit(2)
            }
            SessionChips(turn: chat.turn)
            Composer(chat: chat, newChat: newChat)
        }
        .padding(.horizontal, 16)
        .padding(.top, 8)
        .padding(.bottom, 10)
        .frame(maxWidth: 760)
        .frame(maxWidth: .infinity)
    }
}

/// Back, the 88 pt bird (pet/poke interactive) over its name pill (opens the persona panel),
/// trailing Call and panel buttons, and the chat's title.
internal struct ChatHeader: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    let chat: ChatModel
    let back: (() -> Void)?
    let openPanel: (() -> Void)?
    let panelOpen: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ZStack(alignment: .top) {
                VStack(spacing: -12) {
                    if let persona = chat.persona {
                        BirdView(bird: persona.bird, mood: mood, size: 88, interactive: true)
                    }
                    Button { openPanel?() } label: {
                        Text(chat.persona?.name ?? chat.title)
                            .ui(17, .semibold, look).foregroundStyle(look.palette.foreground)
                            .padding(.horizontal, 16).padding(.vertical, 6)
                            .surface(look, radius: 18, interactive: true)
                    }
                    .buttonStyle(.plain)
                    .disabled(openPanel == nil)
                }
                .frame(maxWidth: .infinity)
                HStack(spacing: 8) {
                    if let back {
                        Button(action: back) {
                            Image(systemName: "chevron.left").font(.system(size: 18, weight: .semibold))
                                .foregroundStyle(look.palette.foreground).roundGlass(look, size: 44)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Back")
                    }
                    Spacer()
                    Button { Task { await chat.startCall() } } label: {
                        Image(systemName: "phone.fill").font(.system(size: 17, weight: .semibold))
                            .foregroundStyle(chat.call.active ? look.palette.green : look.palette.foreground)
                            .roundGlass(look, size: 44)
                    }
                    .buttonStyle(.plain)
                    .disabled(!chat.call.active && (chat.call.starting || chat.isComposerCapturing))
                    .opacity(!chat.call.active && (chat.call.starting || chat.isComposerCapturing) ? 0.45 : 1)
                    .accessibilityLabel("Start voice call")
                    if let openPanel {
                        Button(action: openPanel) {
                            Image(systemName: width == .compact ? "ellipsis" : "sidebar.right")
                                .font(.system(size: 17, weight: .semibold))
                                .foregroundStyle(panelOpen ? look.palette.lead : look.palette.foreground)
                                .roundGlass(look, size: 44)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Persona panel")
                    }
                }
                .padding(.top, 20)
            }
            if chat.persona != nil, chat.title != chat.persona?.name {
                Text(chat.title).ui(34, .bold, look).foregroundStyle(look.palette.foreground)
            }
        }
        .padding(.top, 8)
    }

    private var mood: BirdMood {
        if chat.turn.working { return .working }
        return chat.turn.state == "blocked" ? .needsYou : .idle
    }
}
