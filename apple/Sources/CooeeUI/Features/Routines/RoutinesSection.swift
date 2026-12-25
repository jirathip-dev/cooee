import CooeeFFI
import SwiftUI

/// A bot's routines, in its panel.
internal struct RoutinesSection: View {
    @Environment(\.look) private var look
    let model: PersonaPanelModel
    let panel: PersonaPanelData

    private var routines: RoutinesModel { model.routines }

    var body: some View {
        @Bindable var routines = model.routines
        GroupCard("Routines", trailing: model.threadId == nil ? nil : "+ Add", trailingAction: add) {
            if let problem = routines.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(14)
            }
            ForEach(Array(routines.rows.enumerated()), id: \.element.id) { index, routine in
                if index > 0 { Hairline() }
                HStack(spacing: 10) {
                    Button { Task { await routines.edit(routine, bot: panel.persona.name) } } label: { words(routine) }
                        .buttonStyle(.plain)
                        .disabled(!routine.opens)
                    Toggle(routine.name, isOn: Binding(
                        get: { routine.on },
                        set: { _ in Task { await routines.toggle(routine) } }
                    ))
                    .labelsHidden()
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
            }
        }
        .sheet(item: $routines.open) { RoutineSheetView(routine: $0).environment(\.look, look) }
    }

    private func words(_ routine: RoutineItem) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(routine.name).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
            Text(routine.next ?? routine.when).ui(12, .regular, look).foregroundStyle(look.palette.mute)
        }
        .lineLimit(1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(.rect)
    }

    private func add() {
        guard let thread = model.threadId else { return }
        Task { await routines.add(thread: thread, bot: panel.persona.name) }
    }
}
