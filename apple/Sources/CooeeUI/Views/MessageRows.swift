// The chat's other rows: the owner's message as a bubble (with its files), the agent's reply as markdown, a quiet
// note, the unsent bubble kept after a failed send, the working pill with its time and Stop, and the queued
// messages (send now, edit, remove).
import CooeeFFI
import SwiftUI

internal struct YouBubble: View {
    @Environment(\.look) private var look
    let text: String
    let files: [String]
    var voiceNote: VoiceNoteModel? = nil
    var threadId: String = ""
    var service: ChatService? = nil

    var body: some View {
        let voiceEntry = files.compactMap { name in parseVoiceNote(filename: name).map { (name, $0) } }.first
        let otherFiles = files.filter { $0 != voiceEntry?.0 }
        HStack {
            Spacer(minLength: 48)
            VStack(alignment: .leading, spacing: 10) {
                if let (filename, meta) = voiceEntry {
                    VoiceBubble(
                        seconds: meta.seconds,
                        playing: voiceNote?.playingFile == filename,
                        progress: voiceNote?.progress(for: filename) ?? 0,
                        transcript: text
                    ) {
                        guard let voiceNote else { return }
                        Task {
                            await voiceNote.togglePlayback(filename: filename, threadId: threadId, chatService: service)
                        }
                    }
                } else if !text.isEmpty {
                    Text(text).ui(16, .regular, look).foregroundStyle(look.palette.foreground)
                        .textSelection(.enabled)
                }
                ForEach(otherFiles, id: \.self) { FileChip(name: $0) }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 11)
            .background(bubble, in: .rect(cornerRadius: look.radius(22)))
        }
    }

    private var bubble: Color {
        switch look.mode {
        case .modern: look.palette.lead.opacity(look.palette.dark ? 0.24 : 0.14)
        case .terminal: look.palette.card
        case .scene: look.cardFill
        }
    }
}

internal struct FileChip: View {
    @Environment(\.look) private var look
    let name: String

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "doc.richtext").font(.system(size: 20)).foregroundStyle(look.palette.lead)
            VStack(alignment: .leading, spacing: 1) {
                Text(name).ui(15, .semibold, look).foregroundStyle(look.palette.foreground)
                Text((name as NSString).pathExtension.uppercased()).ui(12, .regular, look)
                    .foregroundStyle(look.palette.mute)
            }
            Spacer(minLength: 0)
        }
    }
}

internal struct NoteRow: View {
    @Environment(\.look) private var look
    let text: String

    var body: some View {
        Text(text).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            .frame(maxWidth: .infinity, alignment: .center)
    }
}

/// The message that didn't go: tap to send it again.
internal struct KeptBubble: View {
    @Environment(\.look) private var look
    let text: String
    let files: [String]
    let retry: () -> Void

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            YouBubble(text: text, files: files).opacity(0.6)
            Button(action: retry) {
                Label("Not sent · tap to retry", systemImage: "exclamationmark.circle")
                    .ui(13, .medium, look).foregroundStyle(look.palette.red)
            }
            .buttonStyle(.plain)
        }
    }
}

internal struct WorkingPill: View {
    @Environment(\.look) private var look
    let since: Date
    let stop: () -> Void

    var body: some View {
        HStack {
            if look.still {
                status(at: .now)
            } else {
                TimelineView(.periodic(from: since, by: 1)) { context in status(at: context.date) }
            }
            Spacer()
            Button(look.mode == .terminal ? "[■ stop]" : "stop", action: stop)
                .buttonStyle(.plain).ui(15, .medium, look).foregroundStyle(look.palette.red)
                .accessibilityLabel("Stop")
        }
    }

    private func status(at now: Date) -> some View {
        HStack(spacing: 8) {
            Circle().fill(look.palette.cyan).frame(width: 7, height: 7)
            Text("working \(Clock.elapsed(now.timeIntervalSince(since)))")
                .ui(15, .regular, look).foregroundStyle(look.palette.mute)
                .monospacedDigit()
        }
    }
}

internal struct QueuedRow: View {
    @Environment(\.look) private var look
    let queued: QueuedMessage
    var canEdit = true
    let sendNow: () -> Void
    let edit: () -> Void
    let remove: () -> Void

    private var summary: String {
        let names = queued.files.joined(separator: ", ")
        if queued.text.isEmpty { return names }
        return names.isEmpty ? queued.text : "\(queued.text) · \(names)"
    }

    var body: some View {
        HStack(spacing: 14) {
            Text(summary).ui(15, .regular, look).foregroundStyle(look.palette.mute).lineLimit(1)
            Spacer(minLength: 8)
            Button("send now", action: sendNow).foregroundStyle(look.palette.foreground)
            if canEdit { Button("edit", action: edit).foregroundStyle(look.palette.mute) }
            Button("remove", action: remove).foregroundStyle(look.palette.red)
        }
        .buttonStyle(.plain)
        .ui(15, .medium, look)
    }
}
