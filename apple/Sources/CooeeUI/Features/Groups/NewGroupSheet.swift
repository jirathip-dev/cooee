import CooeeFFI
import SwiftUI

struct NewGroupSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let app: AppModel
    @State private var name = ""
    /// The bots picked, in the order they answer.
    @State var picked: [String] = []
    @State private var making = false
    @State private var problem: String?
    @State private var key = randomID()

    private var bots: [PersonaCard] { app.sessions.personas }
    private var ready: Bool { picked.count >= GroupSize.fewest && !making }

    var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 0) {
                header
                StackedBirds(seats: picked.compactMap(seat), size: 92)
                    .frame(maxWidth: .infinity).padding(.top, 2).padding(.bottom, 12)
                    .animation(.snappy(duration: 0.2), value: picked)
                label("Name")
                StillField(placeholder: "Named after your first message", text: $name, fontSize: 16)
                    .padding(.horizontal, 14).padding(.vertical, 12)
                    .background(look.palette.card, in: .rect(cornerRadius: 14))
                label("Pick \(GroupSize.fewest) to \(GroupSize.most) bots").padding(.top, 14)
                list
                if let problem {
                    Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(.top, 10)
                }
                buttons
            }
            .padding(.horizontal, 20).padding(.vertical, 16)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        .interactiveDismissDisabled(making)
        .sensoryFeedback(.selection, trigger: picked)
    }

    private var header: some View {
        HStack {
            Text("New group").ui(20, .bold, look).foregroundStyle(look.palette.foreground)
                .accessibilityAddTraits(.isHeader)
            Spacer()
            Button { dismiss() } label: {
                Image(systemName: "xmark").font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(look.palette.foreground).roundGlass(look, size: 44)
            }
            .buttonStyle(.plain).accessibilityLabel("Close")
        }
    }

    private func label(_ text: String) -> some View {
        Text(text).ui(14, .medium, look).foregroundStyle(look.palette.mute).padding(.bottom, 7)
    }

    private var list: some View {
        VStack(spacing: 0) {
            ForEach(Array(bots.enumerated()), id: \.element.id) { index, bot in
                if index > 0 { Hairline(inset: 0) }
                let on = picked.contains(bot.id)
                Button { toggle(bot.id) } label: {
                    BotLine(seat: Seated(bot)) { Tick(on: on) }
                }
                .buttonStyle(.plain)
                .disabled(!on && picked.count == GroupSize.most)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .background(look.palette.card, in: .rect(cornerRadius: 16))
    }

    private var buttons: some View {
        HStack(spacing: 10) {
            Spacer()
            CardButton(label: "Cancel") { dismiss() }
            CardButton(label: making ? "Creating…" : "Create group", strong: true, action: make)
                .disabled(!ready)
        }
        .padding(.top, 18)
    }

    private func seat(_ id: String) -> Seated? { bots.first { $0.id == id }.map(Seated.init) }

    private func toggle(_ id: String) {
        if let at = picked.firstIndex(of: id) { picked.remove(at: at) } else { picked.append(id) }
    }

    private func make() {
        making = true
        problem = nil
        Task {
            problem = await app.createGroup(name, picked, key: key)
            making = false
            if problem == nil { dismiss() }
        }
    }
}

/// A bot in a list: its bird, name and job, then what the list adds.
struct BotLine<End: View>: View {
    @Environment(\.look) private var look
    let seat: Seated
    @ViewBuilder let end: End

    var body: some View {
        HStack(spacing: 14) {
            PortraitView(bird: seat.bird, height: 28, still: true)
            VStack(alignment: .leading, spacing: 1) {
                Text(seat.name).ui(16, .medium, look).foregroundStyle(look.palette.foreground)
                if !seat.job.isEmpty { Text(seat.job).ui(14, .regular, look).foregroundStyle(look.palette.mute) }
            }
            .lineLimit(1)
            Spacer(minLength: 8)
            end
        }
        .padding(.horizontal, 16).padding(.vertical, 11)
        .frame(minHeight: 60)
        .contentShape(.rect)
    }
}

private struct Tick: View {
    @Environment(\.look) private var look
    let on: Bool

    var body: some View {
        Image(systemName: on ? "checkmark.circle.fill" : "circle")
            .font(.system(size: 23, weight: on ? .medium : .light))
            .symbolRenderingMode(.palette)
            .foregroundStyle(on ? look.palette.background : look.palette.edge, look.palette.foreground)
    }
}
