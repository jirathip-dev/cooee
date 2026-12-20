// Persona edit sheet: bird & colorway, name, character, instructions, working folder, pinned toggle,
// model/agent button, rules link, and non-Chief delete confirmation.
import CooeeFFI
import SwiftUI

internal struct PersonaEditView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var model: PersonaPanelModel
    let onSaved: () -> Void
    let onDeleted: () -> Void
    let onOpenAgentPicker: () -> Void
    let onOpenRules: () -> Void

    @State private var confirmDelete = false

    var body: some View {
        VStack(spacing: 0) {
            header
            if let draft = Binding($model.draft) {
                SettingsPage {
                    GroupCard("Bird") {
                        BirdPickerView(bird: draft.bird, avatar: draft.avatar, lockToGalah: draft.wrappedValue.chief)
                    }
                    identityCard(draft)
                    workspaceCard(draft)
                    if !draft.wrappedValue.chief {
                        ActionPill(title: "Delete persona", symbol: "trash", tint: look.palette.red) {
                            confirmDelete = true
                        }
                    }
                    if let problem = model.problem {
                        Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
                    }
                }
            }
        }
        .background(Backdrop())
        .confirmationDialog("Delete \(model.draft?.name ?? "this persona")?", isPresented: $confirmDelete, titleVisibility: .visible) {
            Button("Delete persona", role: .destructive) {
                Task {
                    if await model.deletePersona() {
                        onDeleted()
                        dismiss()
                    }
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Its chats stay in history, but the persona will be removed.")
        }
    }

    private var header: some View {
        HStack {
            ActionPill(title: "Cancel") {
                model.draft = nil
                dismiss()
            }
            Spacer()
            Text("Edit persona").ui(17, .semibold, look).foregroundStyle(look.palette.foreground)
            Spacer()
            ActionPill(title: "Save", prominent: true, disabled: model.busy || (model.draft?.name.trimmingCharacters(in: .whitespaces).isEmpty ?? true)) {
                Task {
                    if await model.saveDraft() != nil {
                        onSaved()
                        dismiss()
                    }
                }
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 14)
    }

    private func identityCard(_ draft: Binding<PersonaDetail>) -> some View {
        GroupCard("Identity") {
            fieldRow("Name", text: draft.name, placeholder: "Analyst")
            Hairline()
            multilineRow("Character", text: draft.character, placeholder: "Short description of voice and focus")
            Hairline()
            multilineRow("Instructions", text: draft.instructions, placeholder: "How this persona should work")
        }
    }

    private func workspaceCard(_ draft: Binding<PersonaDetail>) -> some View {
        GroupCard("Setup") {
            fieldRow("Working folder", text: draft.folder, placeholder: "~/workspace")
            Hairline()
            Button(action: onOpenAgentPicker) {
                SettingRow(symbol: "cpu", title: "Model", subtitle: model.modelLabel)
            }
            .buttonStyle(.plain)
            Hairline()
            Button(action: onOpenRules) {
                SettingRow(symbol: "checkmark.shield", title: "Rules", subtitle: "Allow, ask & deny permissions")
            }
            .buttonStyle(.plain)
            Hairline()
            Toggle(isOn: draft.pinned) {
                Text("Pin to top strip").ui(15, .medium, look).foregroundStyle(look.palette.foreground)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
        }
    }

    private func fieldRow(_ label: String, text: Binding<String>, placeholder: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).ui(12, .medium, look).foregroundStyle(look.palette.mute)
            TextField(placeholder, text: text)
                .textFieldStyle(.plain)
                .ui(15, .regular, look)
                .foregroundStyle(look.palette.foreground)
        }
        .padding(14)
    }

    private func multilineRow(_ label: String, text: Binding<String>, placeholder: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).ui(12, .medium, look).foregroundStyle(look.palette.mute)
            TextField(placeholder, text: text, axis: .vertical)
                .textFieldStyle(.plain)
                .lineLimit(2...6)
                .ui(15, .regular, look)
                .foregroundStyle(look.palette.foreground)
        }
        .padding(14)
    }
}
