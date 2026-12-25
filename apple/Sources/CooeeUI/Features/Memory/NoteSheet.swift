// One thing a bot remembers: a new note, or one to change or forget.
import CooeeFFI
import SwiftUI

internal struct NoteSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let model: MemoryModel
    let name: String
    let note: MemoryNote?
    @State private var text: String
    @FocusState private var typing: Bool

    init(model: MemoryModel, name: String, note: MemoryNote?) {
        self.model = model
        self.name = name
        self.note = note
        _text = State(initialValue: note?.text ?? "")
    }

    var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 0) {
                header
                field.padding(.top, 12)
                if let note {
                    Text(noteOrigin(note: note, bot: name, clock: .now))
                        .ui(14, .regular, look).foregroundStyle(look.palette.mute)
                        .padding(.horizontal, 4).padding(.top, 9)
                }
                if let problem = model.problem {
                    Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
                        .padding(.horizontal, 4).padding(.top, 10)
                }
                buttons
            }
            .padding(.horizontal, 20).padding(.vertical, 16)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        .presentationDetents([.medium, .large])
        .interactiveDismissDisabled(model.busy || model.canSave(text, over: note))
        .onAppear {
            model.problem = nil
            typing = note == nil
        }
    }

    private var header: some View {
        HStack {
            Text(note == nil ? "New note" : "Edit note").ui(20, .bold, look)
                .foregroundStyle(look.palette.foreground).accessibilityAddTraits(.isHeader)
            Spacer()
            Button { dismiss() } label: {
                Image(systemName: "xmark").font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(look.palette.foreground).roundGlass(look, size: 44)
            }
            .buttonStyle(.plain).accessibilityLabel("Close").disabled(model.busy)
        }
    }

    private var field: some View {
        Group {
            if look.still {
                Text(text)
            } else {
                TextField("What \(name) should remember", text: $text, axis: .vertical)
                    .textFieldStyle(.plain).lineLimit(3...10).focused($typing)
            }
        }
        .ui(16, .regular, look).foregroundStyle(look.palette.foreground)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 14).padding(.vertical, 12)
        .background(look.palette.card, in: .rect(cornerRadius: 14))
        .disabled(model.busy)
    }

    private var buttons: some View {
        HStack(spacing: 10) {
            if let note {
                Button { run { await model.delete(note) } } label: {
                    Text("Forget").ui(15, .semibold, look).foregroundStyle(look.palette.red)
                        .padding(.horizontal, 16).frame(minHeight: 36)
                        .background(look.palette.raised, in: .rect(cornerRadius: 18))
                }
                .buttonStyle(.plain).disabled(model.busy)
            }
            Spacer()
            CardButton(label: "Cancel") { dismiss() }.disabled(model.busy)
            CardButton(label: "Save", strong: true) {
                run { if let note { await model.edit(note, to: text) } else { await model.add(text) } }
            }
            .disabled(!model.canSave(text, over: note))
        }
        .padding(.top, 18)
    }

    /// Closes once the change is made. When it can't be, the text stays and the reason shows.
    private func run(_ change: @escaping () async -> Bool) {
        Task { if await change() { dismiss() } }
    }
}
