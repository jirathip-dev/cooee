import CooeeFFI
import SwiftUI

/// A bot's routines, in its panel.
internal struct RoutinesSection: View {
    @Environment(\.look) private var look
    let model: PersonaPanelModel
    let panel: PersonaPanelData

    var body: some View {
        let teachRoutine = panel.teach.first { $0.action == "routine" }
        return GroupCard("Routines", trailing: "+ Add", trailingAction: {
            if let teachRoutine { Task { await model.teach(teachRoutine) } }
        }) {
            if let problem = model.routines.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(14)
            }
            ForEach(Array(model.routines.rows.enumerated()), id: \.element.id) { idx, routine in
                if idx > 0 { Hairline() }
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(routine.name).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                        Text(routine.next ?? routine.when).ui(12, .regular, look).foregroundStyle(look.palette.mute)
                    }
                    Spacer()
                    Toggle("", isOn: Binding(
                        get: { routine.on },
                        set: { _ in Task { await model.routines.toggle(routine) } }
                    ))
                    .labelsHidden()
                    Button { Task { await model.routines.delete(routine) } } label: {
                        Image(systemName: "trash").font(.system(size: 13)).foregroundStyle(look.palette.mute)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Delete routine")
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
            }
        }
    }
}
