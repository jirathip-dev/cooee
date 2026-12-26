import CooeeFFI
import SwiftUI

/// A bot's skills, in its panel.
internal struct SkillsSection: View {
    @Environment(\.look) private var look
    let model: PersonaPanelModel
    let panel: PersonaPanelData

    var body: some View {
        @Bindable var skills = model.skills
        GroupCard("Skills", trailing: "Teach", trailingAction: teach) {
            if let problem = skills.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(14)
            }
            if skills.rows.isEmpty {
                Text("None yet.").ui(13, .regular, look).foregroundStyle(look.palette.mute).padding(14)
            }
            ForEach(Array(skills.rows.enumerated()), id: \.element.name) { index, skill in
                if index > 0 { Hairline() }
                Button { Task { await skills.edit(skill, bot: panel.persona.name) } } label: { SkillWords(skill: skill) }
                    .buttonStyle(.plain)
                    .accessibilityHint("Opens the skill")
            }
        }
        .sheet(item: $skills.open) { SkillSheet(skill: $0).environment(\.look, look) }
        .sheet(item: $skills.teaching) { TeachSheet(teacher: $0).environment(\.look, look) }
    }

    private func teach() {
        model.skills.teach(thread: model.threadId, bot: panel.persona.name)
    }
}

/// A skill in a list: its name, and when the bot uses it.
internal struct SkillWords: View {
    @Environment(\.look) private var look
    let skill: SkillItem

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(skillTitle(name: skill.name)).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
            if !skill.description.isEmpty {
                Text(skill.description).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
        }
        .lineLimit(1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 14).padding(.vertical, 10)
        .contentShape(.rect)
    }
}
