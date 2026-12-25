// The composer: +, the message, the microphone, then send, or stop while the bot works.
import CooeeFFI
import SwiftUI

public struct Composer: View {
    @Environment(\.look) private var look
    @Bindable var chat: ChatModel
    @State private var menu = false
    @State private var shifted = false
    @GestureState private var micPressed = false
    @State private var micPress = MicPress()
    @State private var hold: Task<Void, Never>?
    @FocusState private var focused: Bool
    var newChat: () -> Void = {}

    public init(chat: ChatModel, newChat: @escaping () -> Void = {}) {
        self.chat = chat
        self.newChat = newChat
    }

    private var matches: [SlashCommand] { Commands.matching(chat.draft, in: chat.commands) }
    private var named: [Seated] { Mention.matches(chat.draft, in: chat.seats) }
    private var typing: Bool {
        !chat.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !chat.attached.isEmpty
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !matches.isEmpty, chat.voiceNote.phase == .idle, !chat.dictation.active {
                SlashList(typed: chat.draft, commands: matches) { pick($0) }
            }
            if !named.isEmpty, chat.voiceNote.phase == .idle, !chat.dictation.active {
                MentionList(bots: named) { chat.naming($0) }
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
        .feels(recording: chat.voiceNote.phase)
        .sensoryFeedback(.impact(weight: .medium), trigger: chat.dictation.active)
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
            case .untranscribed(let note):
                UntranscribedBar(
                    seconds: note.audio.seconds,
                    discard: { chat.voiceNote.discardUntranscribed() },
                    edit: { chat.editUntranscribed() },
                    retry: { Task { await chat.retryTranscription() } }
                )
            case .idle, .holding:
                HStack(alignment: .bottom, spacing: 0) {
                    if chat.voiceNote.phase == .holding {
                        RecordingBar(clock: chat.voiceNote.clockText, dragX: chat.voiceNote.dragOffset.width)
                    } else {
                        menuButton
                        field
                    }
                    sendOrMic
                }
                .padding(.horizontal, 3)
                .padding(.vertical, 2)
                .surface(look, radius: 25)
            }
    }

    private var menuButton: some View {
        Button { menu = true } label: {
            Image(systemName: "plus").font(.system(size: 19, weight: .medium))
                .foregroundStyle(look.palette.foreground)
                .frame(width: 44, height: 44).contentShape(.circle)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Attachments and commands")
    }

    private var promptText: String {
        "Message \(chat.persona?.name ?? chat.title)"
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
                .tint(chat.isGroup ? look.palette.foreground : chat.bubble(look))
                .focused($focused)
                .submitLabel(.send)
                .onKeyPress(.return, phases: .down) { press in
                    if press.modifiers.contains(.shift) {
                        shifted = true
                        chat.draft += "\n"
                    } else {
                        enter()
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
                    enter()
                }
            }
        }
        .padding(.vertical, 11)
        .frame(minWidth: 44, maxWidth: .infinity, minHeight: 44, alignment: .leading)
    }

    @ViewBuilder private var sendOrMic: some View {
        let idle = chat.voiceNote.phase == .idle
        let stops = chat.turn.replying && !typing
        if !typing || !idle { microphone }
        if idle {
            Button {
                if stops { Task { await chat.stop() } } else { send() }
            } label: {
                Image(systemName: stops ? "stop.fill" : "arrow.up")
                    .contentTransition(.symbolEffect(.replace))
                    .font(.system(size: stops ? 13 : 17, weight: .semibold))
                    .foregroundStyle(chat.isGroup ? look.palette.background : look.palette.onBubble)
                    .frame(width: 36, height: 36)
                    .background(chat.isGroup ? look.palette.foreground : chat.bubble(look), in: .circle)
                    .opacity(typing || stops ? 1 : 0.45)
                    .frame(width: 44, height: 44).contentShape(.circle)
            }
            .buttonStyle(.plain)
            .disabled(!typing && !stops)
            .accessibilityLabel(stops ? "Stop" : "Send")
        }
    }

    private var microphone: some View {
        ZStack(alignment: .bottom) {
            if chat.voiceNote.phase == .holding {
                HeldMic(level: chat.voiceNote.level, dragY: chat.voiceNote.dragOffset.height)
                    .allowsHitTesting(false)
            } else {
                Image(systemName: "mic").font(.system(size: 17, weight: .medium))
                    .foregroundStyle(look.palette.mute).frame(width: 44, height: 44)
            }
        }
        .frame(width: 44, height: 44).contentShape(.circle)
        .opacity(chat.call.isCapturing ? 0.4 : 1)
        .allowsHitTesting(!chat.call.isCapturing && !chat.dictation.isCapturing)
        .gesture(micGesture)
        .accessibilityElement()
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel("Dictate")
        .accessibilityHint("Hold to record a voice note")
        .accessibilityAction { Task { await chat.startDictation() } }
        .accessibilityAction(named: "Record voice note") {
            chat.voiceNote.startHoldGesture()
            chat.voiceNote.updateHoldGesture(CGSize(width: 0, height: -160))
        }
        .onChange(of: micPressed) { _, down in if !down { cancelPress() } }
        .onDisappear { cancelPress() }
    }

    private var micGesture: some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($micPressed) { _, down, _ in down = true }
            .onChanged { value in
                guard !chat.call.isCapturing, !chat.dictation.isCapturing else { return }
                if micPress.begin() {
                    hold = Task { @MainActor in
                        try? await Task.sleep(for: .milliseconds(320))
                        guard !Task.isCancelled, micPress.beginRecording() else { return }
                        chat.voiceNote.handleHoldDragChanged(.zero)
                    }
                }
                micPress.move(travel: hypot(value.translation.width, value.translation.height))
                if micPress.recording { chat.voiceNote.handleHoldDragChanged(value.translation) }
            }
            .onEnded { value in
                hold?.cancel()
                hold = nil
                let action = micPress.end(travel: hypot(value.translation.width, value.translation.height))
                if action == .note {
                    chat.voiceNote.handleHoldDragEnded { transcript, audio in
                        await chat.sendVoiceNote(transcript: transcript, audio: audio)
                    }
                } else if action == .dictate {
                    Task { await chat.startDictation() }
                }
            }
    }

    private func cancelPress() {
        hold?.cancel()
        hold = nil
        micPress = MicPress()
        chat.voiceNote.handleHoldDragCancelled()
    }

    /// Return picks the first bot while a name is being typed, and sends otherwise.
    private func enter() {
        if let bot = named.first { chat.naming(bot) } else { send() }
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
        .clipShape(.rect(cornerRadius: 22))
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
