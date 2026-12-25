// The chat's quieter rows: a note or a day, a message that didn't go, and the messages waiting for the turn to end.
import CooeeFFI
import SwiftUI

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
    let drop: () -> Void

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            YouBubble(text: text, files: files).opacity(0.6).environment(\.openFile, nil)
            Button(action: retry) {
                Label("Not sent · tap to retry", systemImage: "exclamationmark.circle")
                    .ui(13, .medium, look).foregroundStyle(look.palette.red)
            }
            .buttonStyle(.plain)
        }
        .contextMenu {
            Button("Send again", systemImage: "arrow.up", action: retry)
            Button("Delete", systemImage: "trash", role: .destructive, action: drop)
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
