import CooeeFFI
import SwiftUI

/// A bot's skills and the ones it can add, in its panel.
internal struct SkillsSection: View {
    @Environment(\.look) private var look
    let model: PersonaPanelModel
    let panel: PersonaPanelData

    var body: some View {
        let teachSkill = panel.teach.first { $0.action == "skill" }
        return GroupCard("Skills", trailing: teachSkill == nil ? nil : "Teach", trailingAction: {
            if let teachSkill { Task { await model.teach(teachSkill) } }
        }) {
            ForEach(Array(panel.skills.enumerated()), id: \.element.name) { idx, skill in
                if idx > 0 { Hairline() }
                VStack(alignment: .leading, spacing: 2) {
                    Text(skill.name).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                    if !skill.description.isEmpty {
                        Text(skill.description).ui(12, .regular, look).foregroundStyle(look.palette.mute).lineLimit(2)
                    }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
            }
            if !panel.library.isEmpty {
                if !panel.skills.isEmpty { Hairline() }
                ForEach(Array(panel.library.enumerated()), id: \.element.name) { idx, skill in
                    if idx > 0 { Hairline() }
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(skill.name).ui(14, .medium, look).foregroundStyle(look.palette.mute)
                            Text(skill.description).ui(12, .regular, look).foregroundStyle(look.palette.mute).lineLimit(1)
                        }
                        Spacer()
                        ActionPill(title: "Add") { Task { await model.addLibrarySkill(skill) } }
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                }
            }
        }
    }
}
