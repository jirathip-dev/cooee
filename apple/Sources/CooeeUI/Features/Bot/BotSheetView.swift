import CooeeFFI
import SwiftUI

/// A bot, new or made: its bird, name, what it does, model and effort (`docs/design`, "bot").
struct BotSheetView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var bot: BotEditor
    @State private var asking = false

    var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 0) {
                header
                BirdPicker(bot: bot).padding(.top, 14).padding(.bottom, 14)
                label("Name")
                StillField(placeholder: "Scout", text: $bot.draft.name).fieldCard(look)
                    .accessibilityLabel("Name")
                label("What it does").padding(.top, 12)
                about
                seat.padding(.top, 12)
                Fault(bot.problem)
                buttons
            }
            .padding(.horizontal, 18).padding(.vertical, 20)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .background(Backdrop())
        .interactiveDismissDisabled(bot.doing != nil || bot.changed)
        .sensoryFeedback(.selection, trigger: bot.draft.avatar)
    }

    private var header: some View {
        HStack {
            Text(bot.isNew ? "New bot" : "Edit bot").ui(18, .bold, look).foregroundStyle(look.palette.foreground)
                .accessibilityAddTraits(.isHeader)
            Spacer()
            Button { dismiss() } label: {
                Image(systemName: "xmark").font(.system(size: 15, weight: .medium))
                    .foregroundStyle(look.palette.foreground).roundGlass(look, size: 36)
            }
            .buttonStyle(.plain).disabled(bot.doing != nil).accessibilityLabel("Close")
        }
    }

    private func label(_ text: String) -> some View {
        Text(text).ui(13, .medium, look).foregroundStyle(look.palette.mute).padding(.bottom, 5)
    }

    @ViewBuilder private var about: some View {
        let hint = "Finds quiet places and checks opening times."
        let text = bot.draft.about
        Group {
            if look.still {
                Text(text.isEmpty ? hint : text)
                    .foregroundStyle(text.isEmpty ? look.palette.mute : look.palette.foreground)
            } else {
                TextField(hint, text: $bot.draft.about, axis: .vertical)
                    .textFieldStyle(.plain)
                    .lineLimit(2...8)
                    .foregroundStyle(look.palette.foreground)
                    .accessibilityLabel("What it does")
            }
        }
        .ui(15, .regular, look)
        .frame(maxWidth: .infinity, minHeight: 46, alignment: .topLeading)
        .fieldCard(look)
    }

    private var seat: some View {
        HStack(alignment: .top, spacing: 10) {
            VStack(alignment: .leading, spacing: 0) {
                label("Model")
                Drop(name: "Model", shown: bot.model.isEmpty ? "Pick a model" : bot.model) {
                    ForEach(bot.sheet.plans, id: \.self, content: models)
                }
            }
            VStack(alignment: .leading, spacing: 0) {
                label("Effort")
                Drop(name: "Effort", shown: effortLabel(effort: bot.draft.effort)) {
                    ForEach(bot.efforts, id: \.self) { effort in
                        line(effortLabel(effort: effort), on: bot.draft.effort == effort) { bot.draft.effort = effort }
                    }
                }
            }
        }
    }

    @ViewBuilder private func models(_ plan: ModelPlan) -> some View {
        if plan.usable {
            Section(plan.title) {
                line("Default", on: bot.has("", on: plan)) { bot.pick("", on: plan) }
                ForEach(plan.models, id: \.id) { model in
                    line(model.name, on: bot.has(model.id, on: plan)) { bot.pick(model.id, on: plan) }
                }
            }
        } else {
            Section { Button("\(plan.title) · signed out") {}.disabled(true) }
        }
    }

    @ViewBuilder private func line(_ name: String, on: Bool, pick: @escaping () -> Void) -> some View {
        Button(action: pick) {
            if on { Label(name, systemImage: "checkmark") } else { Text(name) }
        }
    }

    private var buttons: some View {
        HStack(spacing: 10) {
            if let removal = bot.sheet.removal {
                CardButton(label: bot.doing == .remove ? "Removing…" : "Remove", tint: look.palette.red) {
                    asking = true
                }
                .disabled(bot.doing != nil)
                .confirmationDialog(
                    "Remove \(bot.sheet.draft.name)?", isPresented: $asking, titleVisibility: .visible
                ) {
                    Button("Remove", role: .destructive) { Task { if await bot.remove() { dismiss() } } }
                    Button("Cancel", role: .cancel) {}
                } message: {
                    Text(removal)
                }
            }
            Spacer()
            CardButton(label: "Cancel") { dismiss() }.disabled(bot.doing != nil)
            CardButton(label: saveLabel, strong: true) { Task { if await bot.save() { dismiss() } } }
                .disabled(!bot.canSave)
                .opacity(bot.canSave ? 1 : 0.45)
        }
        .padding(.top, 20)
    }

    private var saveLabel: String {
        if bot.isNew { return bot.doing == .save ? "Creating…" : "Create bot" }
        return bot.doing == .save ? "Saving…" : "Save"
    }
}

/// A field that opens a menu.
private struct Drop<Choices: View>: View {
    @Environment(\.look) private var look
    let name: String
    let shown: String
    @ViewBuilder let choices: Choices

    var body: some View {
        if look.still {
            face
        } else {
            Menu { choices } label: { face }
                .buttonStyle(.plain)
                .accessibilityLabel(name).accessibilityValue(shown)
        }
    }

    private var face: some View {
        HStack(spacing: 5) {
            Text(shown).ui(15, .regular, look).lineLimit(1)
            Spacer(minLength: 0)
            Image(systemName: "chevron.down").font(.system(size: 11, weight: .medium))
        }
        .foregroundStyle(look.palette.foreground)
        .fieldCard(look)
        .contentShape(.rect)
    }
}
