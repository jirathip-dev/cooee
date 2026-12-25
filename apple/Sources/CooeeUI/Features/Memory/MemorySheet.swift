// Memory notes sheet opened from the Persona Panel's pinned bottom bar (`Memory · N`).
import CooeeFFI
import SwiftUI

internal struct MemorySheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let model: MemoryModel
    let name: String
    @State private var draft = ""
    @State private var confirmClear = false

    private var notes: [MemoryNote] { model.notes }

    var body: some View {
        VStack(spacing: 0) {
            header
            SettingsPage {
                composer
                if let problem = model.problem {
                    Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(.horizontal, 4)
                }
                if notes.isEmpty {
                    Text("No saved notes yet. Add anything you want \(name) to remember across chats.")
                        .ui(14, .regular, look)
                        .foregroundStyle(look.palette.mute)
                        .padding(.horizontal, 4)
                } else {
                    GroupCard("\(notes.count) saved \(notes.count == 1 ? "note" : "notes")") {
                        ForEach(Array(notes.enumerated()), id: \.element.id) { idx, note in
                            if idx > 0 { Hairline() }
                            noteRow(note)
                        }
                    }
                }
            }
        }
        .background(Backdrop())
        .onDisappear { model.problem = nil }
        .confirmationDialog("Clear all memory for \(name)?", isPresented: $confirmClear, titleVisibility: .visible) {
            Button("Clear all", role: .destructive) { Task { await model.clear() } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Saved notes will be removed permanently.")
        }
    }

    private var header: some View {
        HStack {
            Text("\(name)'s memory").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
            Spacer()
            if !notes.isEmpty {
                ActionPill(title: "Clear", tint: look.palette.red) { confirmClear = true }
            }
            ActionPill(title: "Done") { dismiss() }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 14)
    }

    private var composer: some View {
        HStack(spacing: 10) {
            TextField("Remember something…", text: $draft, axis: .vertical)
                .textFieldStyle(.plain)
                .ui(15, .regular, look)
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .surface(look, radius: 16, interactive: true)
                .onSubmit(add)
            ActionPill(
                title: "Add",
                prominent: true,
                disabled: draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ) { add() }
        }
    }

    private func noteRow(_ note: MemoryNote) -> some View {
        HStack(alignment: .top, spacing: 10) {
            VStack(alignment: .leading, spacing: 4) {
                Text(note.text).ui(15, .regular, look).foregroundStyle(look.palette.foreground)
                Text("\(note.by) · \(PanelDates.shortDate(note.at))")
                    .ui(12, .regular, look)
                    .foregroundStyle(look.palette.mute)
            }
            Spacer(minLength: 8)
            Button {
                Task { await model.delete(note) }
            } label: {
                Image(systemName: "trash")
                    .font(.system(size: 13))
                    .foregroundStyle(look.palette.mute)
                    .padding(6)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Forget note")
        }
        .padding(14)
    }

    private func add() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        draft = ""
        Task {
            if await !model.add(text), draft.isEmpty { draft = text }
        }
    }
}
