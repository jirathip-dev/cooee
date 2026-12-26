// One skill: its name, when the bot uses it and what it says, to change or remove.
import CooeeFFI
import SwiftUI

internal struct SkillSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var skill: SkillEditor
    @State private var asking = false

    var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 0) {
                SkillHeader(title: skill.title, busy: skill.doing != nil) { dismiss() }
                SkillLabel("Name").padding(.top, 12)
                StillField(placeholder: "Trip notes", text: $skill.name, fontSize: 16).skillBox(look)
                    .accessibilityLabel("Name")
                SkillLabel("When \(skill.bot) uses it").padding(.top, 14)
                long("For planning a trip", $skill.when, lines: 1).accessibilityLabel("When \(skill.bot) uses it")
                SkillLabel("What it says").padding(.top, 14)
                long("What \(skill.bot) does, step by step", $skill.text, lines: 8).accessibilityLabel("What it says")
                SkillProblem(why: skill.problem)
                buttons
            }
            .disabled(skill.doing != nil)
            .padding(.horizontal, 20).padding(.vertical, 16)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        .interactiveDismissDisabled(skill.doing != nil || skill.canSave)
    }

    private func long(_ hint: String, _ text: Binding<String>, lines: Int) -> some View {
        Group {
            if look.still {
                Text(text.wrappedValue.isEmpty ? hint : text.wrappedValue)
            } else {
                TextField(hint, text: text, axis: .vertical).textFieldStyle(.plain).lineLimit(lines...)
            }
        }
        .ui(16, .regular, look).foregroundStyle(look.palette.foreground)
        .skillBox(look)
    }

    private var buttons: some View {
        HStack(spacing: 10) {
            CardButton(label: skill.doing == .remove ? "Removing…" : "Remove", tint: look.palette.red) {
                asking = true
            }
            .confirmationDialog("Remove \(skill.title)?", isPresented: $asking, titleVisibility: .visible) {
                Button("Remove", role: .destructive) { Task { await skill.remove() } }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("\(skill.bot) stops using it, and its text is deleted. You can’t undo this.")
            }
            Spacer()
            CardButton(label: "Cancel") { dismiss() }
            CardButton(label: skill.doing == .save ? "Saving…" : "Save", strong: true) {
                Task { await skill.save() }
            }
            .disabled(!skill.canSave)
        }
        .padding(.top, 18)
    }
}

/// A skill sheet's title and its way out.
internal struct SkillHeader: View {
    @Environment(\.look) private var look
    let title: String
    let busy: Bool
    let close: () -> Void

    var body: some View {
        HStack {
            Text(title).ui(20, .bold, look).foregroundStyle(look.palette.foreground)
                .accessibilityAddTraits(.isHeader)
            Spacer()
            Button(action: close) {
                Image(systemName: "xmark").font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(look.palette.foreground).roundGlass(look, size: 44)
            }
            .buttonStyle(.plain).accessibilityLabel("Close").disabled(busy)
        }
    }
}

internal struct SkillLabel: View {
    @Environment(\.look) private var look
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text).ui(13, .medium, look).foregroundStyle(look.palette.mute)
            .padding(.horizontal, 4).padding(.bottom, 5)
    }
}

/// Why the last call on a skill failed.
internal struct SkillProblem: View {
    @Environment(\.look) private var look
    let why: String?

    var body: some View {
        if let why {
            Text(why).ui(13, .regular, look).foregroundStyle(look.palette.red)
                .padding(.horizontal, 4).padding(.top, 10)
        }
    }
}

extension View {
    /// The box a skill's name, use or text is in.
    func skillBox(_ look: Look) -> some View {
        frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 14).padding(.vertical, 12)
            .background(look.palette.card, in: .rect(cornerRadius: 14))
    }
}
