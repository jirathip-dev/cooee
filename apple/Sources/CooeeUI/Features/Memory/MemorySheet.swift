// What a bot remembers (`docs/design`, "Memory"): its notes, newest first, and where each came from.
import CooeeFFI
import SwiftUI

internal struct MemorySheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let model: MemoryModel
    let name: String
    @State private var writing: Writing?
    @State private var asking = false

    private enum Writing: Identifiable {
        case new
        case note(MemoryNote)

        var id: String {
            switch self {
            case .new: ""
            case .note(let note): note.id
            }
        }

        var note: MemoryNote? {
            if case .note(let note) = self { note } else { nil }
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            header
            StillScroll {
                VStack(alignment: .leading, spacing: 0) {
                    Text("What \(name) remembers about you.")
                        .ui(14, .regular, look).foregroundStyle(look.palette.mute)
                        .padding(.bottom, 9)
                    if model.notes.isEmpty {
                        Text("Nothing yet.").ui(14, .regular, look).foregroundStyle(look.palette.mute)
                    } else {
                        list
                        forget
                    }
                    if writing == nil, let problem = model.problem {
                        Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(.top, 10)
                    }
                }
                .padding(.horizontal, 17).padding(.top, 12).padding(.bottom, 24)
                .frame(maxWidth: 640, alignment: .leading).frame(maxWidth: .infinity)
            }
        }
        .background(Backdrop())
        .onAppear { model.problem = nil }
        .sheet(item: $writing, onDismiss: { model.problem = nil }) { writing in
            NoteSheet(model: model, name: name, note: writing.note).environment(\.look, look)
        }
    }

    private var header: some View {
        ZStack {
            Text("Memory").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
                .accessibilityAddTraits(.isHeader)
            HStack {
                round("chevron.left", "Back") { dismiss() }
                Spacer()
                round("plus", "Add a note") { writing = .new }
            }
        }
        .padding(.horizontal, 17).padding(.top, 16)
    }

    private func round(_ symbol: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 16, weight: .medium))
                .foregroundStyle(look.palette.foreground).roundGlass(look, size: 42)
        }
        .buttonStyle(.plain).accessibilityLabel(label)
    }

    private var list: some View {
        VStack(spacing: 0) {
            ForEach(Array(model.notes.enumerated()), id: \.element.id) { index, note in
                if index > 0 { Hairline(inset: 0) }
                Button { writing = .note(note) } label: { row(note) }
                    .buttonStyle(.plain)
                    .accessibilityHint("Edits or forgets the note")
            }
        }
        .background(look.palette.card, in: .rect(cornerRadius: 16))
    }

    private func row(_ note: MemoryNote) -> some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 1) {
                Text(note.text.replacingOccurrences(of: "\n", with: " "))
                    .ui(16, .medium, look).foregroundStyle(look.palette.foreground)
                Text(noteOrigin(note: note, bot: name, clock: .now))
                    .ui(14, .regular, look).foregroundStyle(look.palette.mute)
            }
            .lineLimit(1)
            Spacer(minLength: 8)
            Image(systemName: "chevron.right").font(.system(size: 14, weight: .medium))
                .foregroundStyle(look.palette.mute)
        }
        .padding(.horizontal, 14).padding(.vertical, 10)
        .frame(minHeight: 60)
        .contentShape(.rect)
    }

    private var forget: some View {
        Button { asking = true } label: {
            Text("Forget everything").ui(15, .semibold, look).foregroundStyle(look.palette.red)
                .frame(minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(model.busy)
        .padding(.horizontal, 4).padding(.top, 8)
        .confirmationDialog("Forget everything?", isPresented: $asking, titleVisibility: .visible) {
            Button("Forget everything", role: .destructive) { Task { await model.clear() } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("\(name) loses \(model.count). You can’t undo this.")
        }
    }
}
