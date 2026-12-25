// Chat keeps its portrait and composer anchored while only the transcript scrolls.
import CooeeFFI
import SwiftUI

public struct ChatView: View {
    @Environment(\.look) private var look
    @Environment(\.accessibilityReduceMotion) private var reduced
    @State private var opening = true
    @State private var failed = false
    @State private var leaving = false
    @State private var reading = false
    @State private var nearEnd = true
    @State private var attempt = 0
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
            ChatHeader(chat: chat, back: back.map { action in { leaving = true; action() } },
                openPanel: openPanel, panelOpen: panelOpen, cue: cue, reading: reading)
            if failed {
                VStack(spacing: 14) {
                    Text("Couldn’t open this chat").ui(17, .medium, look)
                    Button("Retry") { attempt += 1 }.buttonStyle(.bordered)
                }.frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if look.still {
                Color.clear
                    .overlay(alignment: .top) { threadContent }
                    .clipped()
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        threadContent
                    }
                    .scrollIndicators(.hidden)
                    .scrollDismissesKeyboard(.interactively)
                    .onScrollPhaseChange { _, phase in
                        reading = phase == .interacting || phase == .decelerating
                    }
                    .onScrollGeometryChange(for: Bool.self) { geometry in
                        geometry.visibleRect.maxY >= geometry.contentSize.height - 56
                    } action: { _, end in
                        // Only the owner's own scroll leaves the end; a message that lands below it is followed.
                        if end || reading { nearEnd = end }
                    }
                    // A short chat sits under its header; a long one opens at, and follows, its end.
                    .defaultScrollAnchor(.top, for: .alignment)
                    .defaultScrollAnchor(.bottom, for: .initialOffset)
                    .defaultScrollAnchor(nearEnd ? .bottom : nil, for: .sizeChanges)
                    .onChange(of: opening) { if !opening && nearEnd { proxy.scrollTo("end", anchor: .bottom) } }
                    .onChange(of: chat.rows.count) {
                        if nearEnd && !reading { proxy.scrollTo("end", anchor: .bottom) }
                    }
                    .overlay(alignment: .bottom) {
                        if !nearEnd {
                            Button {
                                withAnimation(reduced ? nil : .snappy) { proxy.scrollTo("end", anchor: .bottom) }
                            } label: {
                                Image(systemName: "arrow.down").roundGlass(look, size: 40)
                            }
                            .buttonStyle(.plain).accessibilityLabel("Jump to latest")
                            .transition(reduced ? .opacity : .scale(scale: 0.6).combined(with: .opacity))
                        }
                    }
                    .animation(reduced ? nil : .snappy(duration: 0.2), value: nearEnd)
                }
            }
            footer
        }
        .background(Backdrop())
        .attachesDrops(to: chat)
        .feels(chat.felt)
        .opensFiles(of: chat)
        .modifier(CallCoverModifier(call: chat.call, persona: chat.persona, title: chat.title))
        .task(id: attempt) {
            opening = true
            failed = false
            leaving = false
            await chat.open()
            guard !Task.isCancelled else { return }
            failed = chat.items.isEmpty && chat.problem != nil
            opening = false
        }
        .onDisappear { chat.close() }
    }

    private var cue: BirdCue {
        if leaving { return .leave }
        if failed || look.still { return .rest }
        if opening && chat.service != nil && chat.items.isEmpty { return .waiting }
        return .ready
    }

    private var threadContent: some View {
        VStack(alignment: .leading, spacing: 14) {
            if chat.rows.isEmpty && cue == .ready && chat.pending == nil && chat.kept.isEmpty {
                Text(chat.isGroup ? "Say hello to everyone." : "Ask anything, or poke me.").ui(15, .regular, look)
                    .foregroundStyle(look.palette.mute).frame(maxWidth: .infinity)
            }
            ForEach(chat.rows) { row in ChatRowView(chat: chat, row: row).id(row.id) }
            if let pending = chat.pending { YouBubble(text: pending, files: []).opacity(0.6) }
            ForEach(chat.kept) { kept in
                KeptBubble(
                    text: kept.text, files: kept.files.map(\.name),
                    retry: { Task { await chat.resend(kept) } }, drop: { chat.forget(kept) })
            }
            Color.clear.frame(height: 1).id("end")
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
        .environment(\.bubble, chat.bubble(look))
        .environment(\.named, chat.seats)
        .environment(\.react) { item, emoji, on in Task { await chat.react(item, emoji, on: on) } }
        .frame(maxWidth: 760)
        .frame(maxWidth: .infinity)
    }

    private var footer: some View {
        VStack(alignment: .leading, spacing: 10) {
            if chat.isGroup { GroupActivity(chat: chat) } else { ChatActivity(chat: chat) }
            ForEach(chat.queue, id: \.randomId) { queued in
                QueuedRow(
                    queued: queued,
                    canEdit: chat.canEdit(queued),
                    sendNow: { Task { await chat.sendNow(queued) } },
                    edit: { Task { await chat.edit(queued) } },
                    remove: { Task { await chat.remove(queued) } })
            }
            if !failed, cue != .waiting, let problem = chat.activeProblem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).lineLimit(2)
            }
            Composer(chat: chat, newChat: newChat)
                .disabled(failed || cue == .waiting)
        }
        .padding(.horizontal, 16)
        .padding(.top, 8)
        .padding(.bottom, 10)
        .frame(maxWidth: 760)
        .frame(maxWidth: .infinity)
    }
}
