// Composer v2 (#254): `[≡] [field] [mic ↔ Send]`. The menu (≡, `[/]` in Terminal) holds Attach and the commands;
// the field grows, Return sends and Shift-Return adds a line; `/` at its start opens the command list above the
// bar, filtered as you type; the mic becomes Send while there's text. Above it, the session's chips.
import CooeeFFI
import SwiftUI

public struct Composer: View {
    @Environment(\.look) private var look
    @Bindable var chat: ChatModel
    @State private var menu = false
    @State private var shifted = false
    @GestureState private var micPressed = false
    @FocusState private var focused: Bool
    var newChat: () -> Void = {}

    public init(chat: ChatModel, newChat: @escaping () -> Void = {}) {
        self.chat = chat
        self.newChat = newChat
    }

    private var matches: [SlashCommand] { Commands.matching(chat.draft, in: chat.commands) }
    private var typing: Bool { !chat.draft.isEmpty || !chat.attached.isEmpty }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !matches.isEmpty, chat.voiceNote.phase == .idle, !chat.dictation.active {
                SlashList(typed: chat.draft, commands: matches) { pick($0) }
            }
            if !chat.attached.isEmpty { AttachedStrip(chat: chat) }
            if chat.dictation.active {
                DictationBar(
                    text: chat.dictation.text,
                    level: chat.dictation.level,
                    stop: { Task { await chat.dictation.stop() } },
                    send: { Task { await chat.dictation.send { await chat.sendDictation($0) } } }
                )
            } else {
                composerBar
            }
        }
        .sheet(isPresented: $menu) {
            ComposerMenu(chat: chat, pick: { pick($0) }, close: { menu = false })
                .environment(\.look, look)
                .presentationDetents([.medium, .large])
        }
    }

    @ViewBuilder private var composerBar: some View {
        switch chat.voiceNote.phase {
            case .locked:
                LockedBar(
                    clock: chat.voiceNote.clockText,
                    bars: chat.voiceNote.bars,
                    cancel: { Task { await chat.voiceNote.cancel() } },
                    stopToDraft: {
                        Task {
                            await chat.voiceNote.stopToDraft { transcript, audio in
                                chat.attachVoiceNote(transcript: transcript, audio: audio)
                            }
                        }
                    },
                    send: {
                        Task {
                            await chat.voiceNote.sendLocked { transcript, audio in
                                await chat.sendVoiceNote(transcript: transcript, audio: audio)
                            }
                        }
                    }
                )
            case .transcribing:
                HStack(spacing: 10) {
                    ProgressView().controlSize(.small)
                    Text("Transcribing voice note…")
                        .ui(15, .regular, look)
                        .foregroundStyle(look.palette.mute)
                    Spacer()
                }
                .padding(.horizontal, 18)
                .frame(minHeight: 44)
                .surface(look, radius: 22)
            case .idle, .holding:
                HStack(alignment: .bottom, spacing: 10) {
                    if chat.voiceNote.phase == .holding {
                        RecordingBar(clock: chat.voiceNote.clockText, dragX: chat.voiceNote.dragOffset.width)
                    } else {
                        menuButton
                        field
                    }
                    sendOrMic
                }
            }
    }

    private var menuButton: some View {
        Button { menu = true } label: {
            if look.mode == .terminal {
                Text("[/]").ui(17, .semibold, look).foregroundStyle(look.palette.lead).frame(height: 44)
            } else {
                Image(systemName: "line.3.horizontal").font(.system(size: 18, weight: .semibold))
                    .foregroundStyle(look.palette.foreground).roundGlass(look, size: 44)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Menu")
    }

    private var promptText: String {
        look.mode == .terminal ? "> _" : "Message \(chat.persona?.name ?? chat.title)"
    }

    @ViewBuilder private var field: some View {
        Group {
            if look.still {
                Text(chat.draft.isEmpty ? promptText : chat.draft)
                    .ui(17, .regular, look)
                    .foregroundStyle(chat.draft.isEmpty ? look.palette.mute : look.palette.foreground)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(
                    "", text: $chat.draft,
                    prompt: Text(promptText).foregroundStyle(look.palette.mute),
                    axis: .vertical
                )
                .lineLimit(1...6)
                .textFieldStyle(.plain)
                .ui(17, .regular, look)
                .foregroundStyle(look.palette.foreground)
                .focused($focused)
                .submitLabel(.send)
                .onKeyPress(.return, phases: .down) { press in
                    if press.modifiers.contains(.shift) {
                        shifted = true
                        chat.draft += "\n"
                    } else {
                        send()
                    }
                    return .handled
                }
                .onChange(of: chat.draft) { old, new in
                    // The software keyboard's Return types a newline at the end: it sends instead (q1332).
                    guard !shifted, new.count == old.count + 1, new.hasSuffix("\n") else {
                        shifted = false
                        return
                    }
                    chat.draft = old
                    send()
                }
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 11)
        .frame(minHeight: 44)
        .surface(look, radius: 22, interactive: true)
    }

    @ViewBuilder private var sendOrMic: some View {
        if typing && chat.voiceNote.phase == .idle {
            Button(action: send) {
                if look.mode == .terminal {
                    Text("[send]").ui(17, .semibold, look).foregroundStyle(look.palette.lead).frame(height: 44)
                } else {
                    Image(systemName: "arrow.up").font(.system(size: 19, weight: .bold)).foregroundStyle(.black)
                        .frame(width: 44, height: 44).background(look.palette.lead, in: .circle)
                }
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Send")
        } else {
            ZStack(alignment: .bottom) {
                if chat.voiceNote.phase == .holding {
                    HeldMic(level: chat.voiceNote.level, dragY: chat.voiceNote.dragOffset.height)
                        .allowsHitTesting(false)
                } else {
                    Image(systemName: "mic").font(.system(size: 19, weight: .medium))
                        .foregroundStyle(look.palette.foreground).roundGlass(look, size: 44)
                }
            }
            .frame(width: 44, height: 44)
            .contentShape(.circle)
            .opacity(chat.call.isCapturing || chat.dictation.isCapturing ? 0.45 : 1)
            .accessibilityLabel("Voice note")
            .gesture(micGesture)
            .onChange(of: micPressed) { wasPressed, isPressed in
                if wasPressed, !isPressed {
                    chat.voiceNote.handleHoldDragCancelled()
                }
            }
        }
    }

    private var micGesture: some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($micPressed) { _, state, _ in
                state = true
            }
            .onChanged { value in
                guard !chat.call.isCapturing, !chat.dictation.isCapturing else { return }
                chat.voiceNote.handleHoldDragChanged(value.translation)
            }
            .onEnded { _ in
                chat.voiceNote.handleHoldDragEnded { transcript, audio in
                    await chat.sendVoiceNote(transcript: transcript, audio: audio)
                }
            }
    }

    private func send() {
        let text = chat.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if chat.attached.isEmpty, text.lowercased() == "/new" {
            chat.draft = ""
            newChat()
            return
        }
        Task { await chat.submit() }
    }

    private func pick(_ command: SlashCommand) {
        menu = false
        if command.runsNow {
            if command.name == "/new" { newChat() }
            Task { await chat.run(command) }
        } else {
            chat.draft = command.name + " "
            focused = true
        }
    }
}

/// The `/` list: the typed part tinted, the top match highlighted, whose command it is, and what a pick does.
internal struct SlashList: View {
    @Environment(\.look) private var look
    let typed: String
    let commands: [SlashCommand]
    let pick: (SlashCommand) -> Void

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(commands.enumerated()), id: \.element.id) { index, command in
                Button { pick(command) } label: { row(command, top: index == 0) }.buttonStyle(.plain)
                if index < commands.count - 1 { Divider().overlay(look.palette.edge) }
            }
        }
        .clipShape(.rect(cornerRadius: look.radius(22)))
        .surface(look, radius: 22)
    }

    private func row(_ command: SlashCommand, top: Bool) -> some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 4) {
                let typedPart = Text(String(command.name.prefix(typed.count))).foregroundStyle(look.palette.lead)
                let rest = Text(String(command.name.dropFirst(typed.count))).foregroundStyle(look.palette.foreground)
                let hint = Text(command.argument.map { " " + $0 } ?? "").foregroundStyle(look.palette.mute)
                Text("\(typedPart)\(rest)\(hint)").font(.system(size: 17, design: .monospaced))
                Text(command.detail).ui(15, .regular, look).foregroundStyle(look.palette.mute)
            }
            Spacer()
            Text(command.owner).ui(14, .semibold, look).foregroundStyle(look.palette.lead)
            Image(systemName: command.runsNow ? "return" : "character.cursor.ibeam")
                .foregroundStyle(look.palette.mute)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .background(top ? look.palette.lead.opacity(0.16) : .clear)
        .contentShape(.rect)
    }
}

/// The files picked to go with the next message, each with ✕.
internal struct AttachedStrip: View {
    @Environment(\.look) private var look
    @Bindable var chat: ChatModel

    var body: some View {
        ScrollView(.horizontal) {
            HStack {
                ForEach(Array(chat.attached.enumerated()), id: \.offset) { index, file in
                    HStack(spacing: 6) {
                        Image(systemName: "doc")
                        Text(file.name).lineLimit(1)
                        Button { chat.attached.remove(at: index) } label: { Image(systemName: "xmark.circle.fill") }
                            .buttonStyle(.plain)
                    }
                    .ui(14, .regular, look)
                    .foregroundStyle(look.palette.foreground)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(look.palette.card, in: .capsule)
                }
            }
        }
        .scrollIndicators(.hidden)
    }
}

/// The session's chips over the composer: how hard it thinks and its approval mode.
internal struct SessionChips: View {
    @Environment(\.look) private var look
    let turn: TurnState

    var body: some View {
        let chips = [("How hard it thinks", turn.effort), ("Mode", turn.policy.map(Self.mode))]
            .compactMap { name, value in value.map { (name, $0) } }
        if !chips.isEmpty {
            HStack(spacing: 10) {
                ForEach(chips, id: \.0) { name, value in
                    Text("\(Text(name + " ").foregroundStyle(look.palette.mute))\(value)")
                        .ui(14, .regular, look).foregroundStyle(look.palette.foreground)
                        .padding(.horizontal, 14).padding(.vertical, 8)
                        .surface(look, radius: 16, interactive: true)
                }
            }
        }
    }

    private static func mode(_ policy: Policy) -> String { policy == .allow ? "Go ahead" : "Ask me first" }
}
