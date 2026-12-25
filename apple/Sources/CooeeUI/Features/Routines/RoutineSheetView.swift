import CooeeFFI
import SwiftUI

/// A routine, new or made: when it runs, what it does and how its last runs went (`docs/design`, "routine").
struct RoutineSheetView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var routine: RoutineEditor
    @State private var asking = false

    var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 0) {
                header
                label("Runs").padding(.top, 16)
                RoutineKinds(waits: $routine.waits)
                Group {
                    if routine.waits { EventFields(routine: routine) } else { ScheduleFields(routine: routine) }
                }
                .padding(.top, 9)
                label("What to do").padding(.top, 14)
                prompt
                Fault(routine.fault(.prompt))
                if !routine.isNew {
                    label("Last runs").padding(.top, 14)
                    lastRuns
                }
                Fault(routine.fault(nil))
                buttons
            }
            .padding(.horizontal, 18).padding(.vertical, 20)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        .interactiveDismissDisabled(routine.doing != nil)
    }

    private var header: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 1) {
                StillField(placeholder: "Name", text: $routine.draft.name, fontSize: 20, weight: .bold)
                    .accessibilityLabel("Name")
                Text("\(routine.bot) · \(routine.sheet.next)")
                    .ui(13, .regular, look).foregroundStyle(look.palette.mute)
                Fault(routine.fault(.name))
            }
            if !routine.isNew {
                Toggle("On", isOn: $routine.on).labelsHidden().tint(look.palette.green)
            }
        }
    }

    private func label(_ text: String) -> some View {
        Text(text).ui(13, .medium, look).foregroundStyle(look.palette.mute).padding(.bottom, 5)
            .accessibilityAddTraits(.isHeader)
    }

    @ViewBuilder private var prompt: some View {
        let hint = "List three things for today."
        let text = routine.draft.prompt
        Group {
            if look.still || routine.draft.script {
                Text(text.isEmpty ? hint : text)
                    .foregroundStyle(text.isEmpty || routine.draft.script ? look.palette.mute : look.palette.foreground)
            } else {
                TextField(hint, text: $routine.draft.prompt, axis: .vertical)
                    .textFieldStyle(.plain)
                    .lineLimit(2...10)
                    .foregroundStyle(look.palette.foreground)
                    .accessibilityLabel("What to do")
            }
        }
        .ui(15, .regular, look)
        .frame(maxWidth: .infinity, minHeight: 46, alignment: .topLeading)
        .fieldCard(look)
    }

    @ViewBuilder private var lastRuns: some View {
        if routine.sheet.runs.isEmpty {
            Text("Not run yet.").ui(13, .regular, look).foregroundStyle(look.palette.mute)
        } else {
            VStack(spacing: 0) {
                ForEach(Array(routine.sheet.runs.enumerated()), id: \.offset) { index, run in
                    if index > 0 { Edge() }
                    HStack(spacing: 11) {
                        Text(run.when).ui(15, .medium, look).foregroundStyle(look.palette.foreground).lineLimit(1)
                            .layoutPriority(1)
                        Spacer(minLength: 0)
                        Text(run.said).ui(13, .regular, look)
                            .foregroundStyle(run.failed ? look.palette.red : look.palette.mute)
                            .multilineTextAlignment(.trailing)
                    }
                    .padding(.horizontal, 13).padding(.vertical, 10)
                    .frame(minHeight: 48)
                    .accessibilityElement(children: .combine)
                }
            }
            .background(look.palette.card, in: .rect(cornerRadius: 16))
        }
    }

    private var buttons: some View {
        HStack(spacing: 10) {
            if !routine.isNew {
                CardButton(label: routine.doing == .delete ? "Deleting…" : "Delete", tint: look.palette.red) {
                    asking = true
                }
                .disabled(routine.doing != nil)
                .confirmationDialog("Delete this routine?", isPresented: $asking, titleVisibility: .visible) {
                    Button("Delete", role: .destructive) { Task { await routine.delete() } }
                    Button("Cancel", role: .cancel) {}
                }
            }
            Spacer()
            CardButton(label: "Cancel") { dismiss() }.disabled(routine.doing != nil)
            CardButton(label: routine.doing == .save ? "Saving…" : "Save", strong: true) {
                Task { await routine.save() }
            }
            .disabled(!routine.canSave)
        }
        .padding(.top, 18)
    }
}

/// The line between two rows of a box.
struct Edge: View {
    @Environment(\.look) private var look

    var body: some View { Rectangle().fill(look.palette.edge).frame(height: 1) }
}

/// Why a value is wrong, under its field.
struct Fault: View {
    @Environment(\.look) private var look
    let why: String?

    init(_ why: String?) { self.why = why }

    var body: some View {
        if let why {
            Text(why).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(.top, 5)
        }
    }
}

extension View {
    /// The box a value of the routine sheet is in.
    func fieldCard(_ look: Look) -> some View {
        padding(.horizontal, 13).padding(.vertical, 10)
            .background(look.palette.card, in: .rect(cornerRadius: 12))
    }
}
