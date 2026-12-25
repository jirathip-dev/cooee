// What was said: the owner's bubble in the bot's colour, and a reply's grey bubbles, which join when they follow
// each other.
import CooeeFFI
import SwiftUI

extension EnvironmentValues {
    /// The owner's bubble, in the colour of the bot they talk to.
    @Entry var bubble: Color? = nil
}

extension View {
    /// A bubble's fill: tight corners where it joins the one above or below.
    func bubble(
        _ fill: Color, joined top: Bool = false, _ bottom: Bool = false, ring: Color? = nil
    ) -> some View {
        let shape = UnevenRoundedRectangle(
            topLeadingRadius: top ? 6 : 18, bottomLeadingRadius: bottom ? 6 : 18, bottomTrailingRadius: 18,
            topTrailingRadius: 18)
        return padding(.horizontal, 14).padding(.vertical, 10)
            .background(fill, in: shape)
            .overlay { if let ring { shape.strokeBorder(ring, lineWidth: 2) } }
    }
}

struct YouBubble: View {
    @Environment(\.bubble) private var bubble
    @Environment(\.look) private var look
    @Environment(\.named) private var named
    let text: String
    let files: [String]
    var mark: Mark? = nil
    var voiceNote: VoiceNoteModel? = nil
    var threadId: String = ""
    var service: ChatService? = nil
    /// A search found it.
    var found = false

    var body: some View {
        let voice = files.compactMap { name in parseVoiceNote(filename: name).map { (name, $0) } }.first
        VStack(alignment: .trailing, spacing: 3) {
            if let (filename, meta) = voice {
                VoiceBubble(
                    seconds: meta.seconds,
                    playing: voiceNote?.playingFile == filename,
                    progress: voiceNote?.progress(for: filename) ?? 0,
                    transcript: text
                ) {
                    guard let voiceNote else { return }
                    Task { await voiceNote.togglePlayback(filename: filename, threadId: threadId, chatService: service) }
                }
                .bubble(look.palette.card)
            } else if !text.isEmpty {
                Text(AttributedString(text).naming(named)).ui(16, .regular, look)
                    .foregroundStyle(look.palette.onBubble)
                    .textSelection(.enabled)
                    .bubble(bubble ?? look.palette.raised, ring: found ? look.palette.lead : nil)
                    .reactable(mark, mine: true)
            }
            ForEach(files.filter { $0 != voice?.0 }, id: \.self) { FileCard(file: ownFile(name: $0)) }
        }
        .padding(.leading, 60)
        .frame(maxWidth: .infinity, alignment: .trailing)
    }
}

struct ReplyBubbles: View {
    @Environment(\.look) private var look
    let parts: [ReplyPart]
    /// The part a search found.
    var found: String? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            ForEach(Array(parts.enumerated()), id: \.element.id) { index, part in
                if let file = part.file {
                    FileCard(file: file)
                } else {
                    MarkdownBlocks(blocks: part.blocks).textSelection(.enabled)
                        .bubble(
                            look.palette.card, joined: index > 0, index < parts.count - 1,
                            ring: part.id == found ? look.palette.lead : nil)
                        .reactable(part.mark)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct FileCard: View {
    @Environment(\.look) private var look
    @Environment(\.openFile) private var openFile
    let file: ChatFile

    var body: some View {
        if let openFile {
            Button { openFile.open(file) } label: { card }.buttonStyle(.plain)
                .matchedTransitionSource(id: file.name, in: openFile.zoom)
        } else {
            card
        }
    }

    private var card: some View {
        HStack(spacing: 12) {
            Text(file.badge).ui(10, .bold, look).foregroundStyle(look.palette.mute)
                .frame(width: 44, height: 52)
                .background(look.palette.background, in: .rect(cornerRadius: 7))
                .overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(look.palette.edge, lineWidth: 1) }
            VStack(alignment: .leading, spacing: 1) {
                Text(file.title).ui(15, .semibold, look).foregroundStyle(look.palette.foreground)
                if !file.about.isEmpty { Text(file.about).ui(13, .regular, look).foregroundStyle(look.palette.mute) }
            }
            .lineLimit(1)
            Spacer(minLength: 0)
            if openFile != nil {
                Image(systemName: "chevron.right").ui(13, .semibold, look).foregroundStyle(look.palette.mute)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
        .frame(maxWidth: 340)
        .background(look.palette.card, in: .rect(cornerRadius: 16))
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}
