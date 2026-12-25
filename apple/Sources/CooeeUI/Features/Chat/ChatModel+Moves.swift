// The owner's moves in a chat.
import CooeeFFI
import Foundation

extension ChatModel {
    /// Sends the draft, runs a slash command (`/model <model>`, `/stop`), or queues behind the turn while the agent
    /// works; a send failure keeps the message as an unsent bubble.
    public func submit() async {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty || !attached.isEmpty else { return }
        if attached.isEmpty, let command = Commands.parse(text), !isGroup || command == .stop {
            await runParsed(command, rawDraft: draft)
            return
        }
        let message = KeptMessage(text: text, files: attached, randomId: randomID())
        draft = ""
        attached = []
        await deliver(message)
    }

    private func runParsed(_ command: ParsedCommand, rawDraft: String) async {
        switch command {
        case .stop:
            draft = ""
            await stop()
        case .model(let model?):
            draft = ""
            if await !pickModel(model), draft.isEmpty {
                draft = rawDraft
            }
        case .model(nil):
            problem = "Enter a model name after /model (or /model default)."
        }
    }

    /// Switches this thread's model (`POST /threads/{id}/model`; empty resets to the agent default). A `nil` effort
    /// keeps the thread's saved effort; `""` resets it to the agent default.
    @discardableResult
    public func pickModel(_ model: String, effort: String? = nil) async -> Bool {
        await attempt { service in
            let item = try await service.pickModel(thread: self.id, model: model, effort: effort)
            self.apply(.item(item: item))
            if var current = self.persona {
                current.model = model
                self.persona = current
            }
        }
    }

    /// Sends a kept message again with its original attachments and key.
    public func resend(_ message: KeptMessage) async {
        guard unsent.take(message) else { return }
        await deliver(message)
    }

    /// Drops a kept message.
    public func forget(_ message: KeptMessage) {
        feel(.picked)
        unsent.take(message)
    }

    private func deliver(_ message: KeptMessage) async {
        guard let service else { return }
        feel(.sent)
        do {
            if turn.working, !isGroup {
                let updated = try await service.queue(
                    thread: id, text: message.text, randomId: message.randomId, files: message.files)
                if !message.files.isEmpty { queuedFiles[message.randomId] = message.files }
                setQueue(updated)
            } else {
                let item = try await service.send(
                    thread: id, text: message.text, randomId: message.randomId, files: message.files)
                apply(.item(item: item))
            }
            problem = nil
            call.clearError()
            dictation.error = nil
            voiceNote.error = nil
        } catch {
            unsent.keep(message)
            problem = error.localizedDescription
            feel(.failed)
        }
    }

    public func stop() async {
        stopped = true
        feel(.stopped)
        await attempt { try await $0.stop(thread: self.id) }
    }

    public func sendNow(_ queued: QueuedMessage) async {
        await attempt { self.setQueue(try await $0.sendNow(thread: self.id, randomId: queued.randomId)) }
    }

    public func remove(_ queued: QueuedMessage) async {
        await attempt { self.setQueue(try await $0.unqueue(thread: self.id, randomId: queued.randomId)) }
    }

    /// Whether `queued` can be taken back into the composer without dropping files whose bytes are only on the server.
    public func canEdit(_ queued: QueuedMessage) -> Bool {
        queued.files.isEmpty || queuedFiles[queued.randomId] != nil
    }

    /// Takes a queued message back into the composer without clobbering the current draft or its attachments.
    public func edit(_ queued: QueuedMessage) async {
        guard canEdit(queued) else {
            problem = "Queued attachments can't be edited after reload."
            return
        }
        let savedFiles = queuedFiles[queued.randomId] ?? []
        if await attempt({ self.setQueue(try await $0.unqueue(thread: self.id, randomId: queued.randomId)) }) {
            if !savedFiles.isEmpty { attached = savedFiles + attached }
            if draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                draft = queued.text
            } else if !queued.text.isEmpty {
                draft = "\(queued.text)\n\(draft)"
            }
        }
    }

    /// Sends the last message again after it got no reply.
    public func retry() async {
        await attempt { try await $0.retry(thread: self.id) }
    }

    /// Gives `emoji` to item `item`, or takes it back.
    public func react(_ item: UInt64, _ emoji: String, on: Bool) async {
        feel(.picked)
        await attempt { try await $0.react(thread: self.id, item: item, emoji: emoji, on: on) }
    }

    /// Answers a bot's own card.
    public func act(_ item: UInt64, _ answer: CardAnswer, in thread: String? = nil) async {
        if await attempt({ try await $0.act(thread: thread ?? self.id, item: item, answer: answer) }) { feel(.approved) }
    }

    /// Answers card `item` with `option` (and a secret's value), after Face ID when the option needs it. In a group,
    /// `thread` is the asking bot's own.
    public func answer(
        _ item: UInt64, _ option: AskOption, title: String, value: String? = nil, in thread: String? = nil
    ) async {
        let answered = await attempt { service in
            var passkey: Assertion?
            if option.faceId {
                if service.serverURL != nil {
                    passkey = try await Passkey.prove(
                        using: self.deviceKey, on: service, reason: "Answer \(title)")
                } else if await !Owner.confirm("Answer \(title)") {
                    throw PasskeyError.notConfirmed
                }
            }
            try await service.answer(
                thread: thread ?? self.id, item: item, option: option.id, value: value, passkey: passkey)
        }
        if answered { feel(option.refuses ? .picked : .approved) }
    }

    /// Runs a picked no-argument command: `/stop` stops the turn; `/new` is handled by `Composer`; `/model <model>`
    /// runs via `submit()` once its argument is typed.
    public func run(_ command: SlashCommand) async {
        draft = ""
        if command.name == "/stop" { await stop() }
    }

    /// Contextual STT hints (persona name and thread title) to improve recognition accuracy.
    public var speechHints: [String] {
        var out: [String] = []
        if let name = persona?.name, !name.isEmpty { out.append(name) }
        if !title.isEmpty, !out.contains(title) { out.append(title) }
        return out
    }

    /// Whether composer dictation or voice-note capture currently owns the microphone.
    public var isComposerCapturing: Bool { dictation.isCapturing || voiceNote.isCapturing }

    /// Starts or reopens the live voice call on this chat with persona name hints.
    public func startCall() async {
        if call.active {
            call.reopen()
            return
        }
        guard !call.starting, !isComposerCapturing else { return }
        dictation.error = nil
        voiceNote.error = nil
        await call.start(
            threadId: id,
            service: service,
            hints: speechHints,
            isWorking: { [weak self] in self?.turn.working ?? false },
            joining: { turn }
        )
    }

    /// Starts live composer dictation with owner/persona name hints.
    public func startDictation() async {
        guard !call.isCapturing, !voiceNote.isCapturing else { return }
        call.clearError()
        voiceNote.error = nil
        await dictation.start(hints: speechHints)
    }

    /// Sends dictated text as a message in this chat.
    public func sendDictation(_ text: String) async {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let message = KeptMessage(text: trimmed, files: attached, randomId: randomID())
        attached = []
        await deliver(message)
    }

    /// Sends a captured composer voice note (`.m4a` attachment + transcript).
    public func sendVoiceNote(transcript: String, audio: VoiceNoteAudio) async {
        let file = Attachment(name: audio.filename, data: audio.data)
        let message = KeptMessage(text: transcript, files: [file], randomId: randomID())
        await deliver(message)
    }

    /// Attaches a stopped voice note to the composer and fills the draft with its transcript.
    public func attachVoiceNote(transcript: String, audio: VoiceNoteAudio) {
        unsent.attach(audio)
        if !transcript.isEmpty {
            draft = draft.isEmpty ? transcript : "\(draft)\n\(transcript)"
        }
    }

    /// Transcribes the kept voice note again, then sends or attaches it as first asked.
    public func retryTranscription() async {
        await voiceNote.retryTranscription(
            send: { await sendVoiceNote(transcript: $0, audio: $1) },
            attach: { attachVoiceNote(transcript: $0, audio: $1) })
    }

    /// Attaches the kept voice note to the composer, for the owner to type its text.
    public func editUntranscribed() {
        voiceNote.editUntranscribed { attachVoiceNote(transcript: "", audio: $0) }
    }

    @discardableResult
    private func attempt(_ move: (ChatService) async throws -> Void) async -> Bool {
        guard let service else { return false }
        do {
            try await move(service)
            problem = nil
            return true
        } catch {
            problem = error.localizedDescription
            feel(.failed)
            return false
        }
    }
}
