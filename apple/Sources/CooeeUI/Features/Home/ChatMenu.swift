// Press and hold a chat on Home: a peek at its last message, then what you can do to it.
import CooeeFFI
import SwiftUI

extension View {
    func chatMenu(_ row: SessionRow, app: AppModel, look: Look) -> some View { modifier(ChatMenu(row: row, app: app, look: look)) }
}

private struct ChatMenu: ViewModifier {
    let row: SessionRow
    let app: AppModel
    let look: Look
    @State private var renaming = false
    @State private var name = ""

    func body(content: Content) -> some View {
        content
            .contextMenu { items } preview: { ChatPeek(row: row).environment(\.look, look) }
            .swipeActions(edge: .leading) {
                readButton.tint(look.palette.lead)
                pinButton.tint(.gray)
            }
            .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                hideButton.tint(look.palette.red)
                muteButton.tint(.gray)
            }
            .alert("Rename", isPresented: $renaming) {
                TextField("Name", text: $name)
                Button("Cancel", role: .cancel) {}
                Button("Save") {
                    let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !name.isEmpty { move(.rename(name: name)) }
                }
            }
    }

    @ViewBuilder private var items: some View {
        readButton
        pinButton
        muteButton
        Button("Rename", systemImage: "pencil") {
            name = row.title
            renaming = true
        }
        hideButton
    }

    @ViewBuilder private var readButton: some View {
        if row.about.unread {
            Button("Mark read", systemImage: "checkmark") { move(.read) }
        } else {
            Button("Mark unread", systemImage: "circle") { move(.unread) }
        }
    }

    @ViewBuilder private var pinButton: some View {
        if let pinned = row.about.pinned {
            Button(pinned ? "Unpin" : "Pin", systemImage: pinned ? "pin.slash" : "pin") { move(.pin(on: !pinned)) }
        }
    }

    private var muteButton: some View {
        let muted = row.about.muted
        return Button(muted ? "Unmute" : "Mute", systemImage: muted ? "bell" : "bell.slash") { move(.mute(on: !muted)) }
    }

    private var hideButton: some View {
        Button("Hide", systemImage: "eye.slash") { move(.hide) }
    }

    private func move(_ what: ChatMove) { Task { await app.move(row, what) } }
}

struct ChatPeek: View {
    @Environment(\.look) private var look
    let row: SessionRow

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 12) {
                if row.members.isEmpty {
                    PortraitView(bird: row.bird, height: 28, still: true)
                } else {
                    StackedBirds(seats: row.members, size: 38)
                }
                Text(row.title).ui(16, .semibold, look).foregroundStyle(look.palette.foreground).lineLimit(1)
                Spacer(minLength: 8)
                Text(row.time).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
            if !row.last.isEmpty {
                Text(row.last).ui(16, .regular, look).foregroundStyle(look.palette.foreground)
                    .bubble(look.palette.card)
            }
        }
        .padding(16)
        .frame(width: 352, alignment: .leading)
        .background(look.palette.background)
    }
}

extension SessionRow {
    /// When its last message was sent, as its row says it.
    var time: String { at.map { rowTime(at: $0, clock: .now) } ?? "" }
}
