// A group's panel: its name, its bots in the order they answer, and mute.
import CooeeFFI
import SwiftUI

struct GroupPanel: View {
    @Environment(\.look) private var look
    let app: AppModel
    let chat: ChatModel
    let close: () -> Void
    @State private var order = SeatOrder()
    @State private var renaming = false
    @State private var name = ""
    @State private var problem: String?

    private var row: SessionRow? { app.sessions.rows.first { $0.id == chat.id } }
    private var others: [PersonaCard] {
        app.sessions.personas.filter { bot in !chat.seats.contains { $0.id == bot.id } }
    }

    var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 0) {
                header
                bots
                note("They answer in this order. Drag to change it.")
                mute
                note("Each bot keeps its own memory, rules and sign-ins.")
                if let problem { Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(.top, 12) }
            }
            .padding(.horizontal, 20).padding(.vertical, 16)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        .onChange(of: chat.seats, initial: true) { _, seats in order.show(seats) }
        .sensoryFeedback(.selection, trigger: order.seats.map(\.id)) { _, _ in order.dragged != nil }
        .alert("Rename", isPresented: $renaming) {
            TextField("Name", text: $name)
            Button("Cancel", role: .cancel) {}
            Button("Save", action: rename)
        }
    }

    private var header: some View {
        ZStack(alignment: .top) {
            HStack {
                round("pencil", "Rename", action: startRenaming)
                Spacer()
                round("xmark", "Close panel", action: close)
            }
            VStack(spacing: 2) {
                StackedBirds(seats: order.seats, size: 84)
                Button(action: startRenaming) {
                    Text(chat.title).ui(22, .bold, look).foregroundStyle(look.palette.foreground).lineLimit(2)
                        .multilineTextAlignment(.center)
                }
                .buttonStyle(.plain).accessibilityHint("Renames the group")
                Text("\(order.seats.count) bots").ui(14, .regular, look).foregroundStyle(look.palette.mute)
            }
            .padding(.horizontal, 50).padding(.top, 8)
            .frame(maxWidth: .infinity)
        }
        .padding(.bottom, 14)
    }

    private func round(_ symbol: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 15, weight: .semibold))
                .foregroundStyle(look.palette.foreground).roundGlass(look, size: 44)
        }
        .buttonStyle(.plain).accessibilityLabel(label)
    }

    @ViewBuilder private var bots: some View {
        HStack {
            Text("Bots").ui(14, .medium, look).foregroundStyle(look.palette.mute)
            Spacer()
            if order.seats.count < GroupSize.most, !others.isEmpty {
                if look.still { add } else {
                    Menu {
                        ForEach(others, id: \.id) { bot in
                            Button(bot.name) { run { await app.seat(bot.id, in: chat) } }
                        }
                    } label: { add }
                    .menuStyle(.button).buttonStyle(.plain).accessibilityLabel("Add a bot")
                }
            }
        }
        .padding(.horizontal, 4).padding(.bottom, 2)
        VStack(spacing: 0) {
            ForEach(Array(order.seats.enumerated()), id: \.element.id) { index, seat in
                line(seat, at: index)
            }
        }
        .background(look.palette.card, in: .rect(cornerRadius: 16))
    }

    private var add: some View {
        Text("+ Add").ui(14, .semibold, look).foregroundStyle(look.palette.lead).frame(minHeight: 36).contentShape(.rect)
    }

    private func line(_ seat: Seated, at index: Int) -> some View {
        let held = order.dragged == seat.id
        return BotLine(seat: seat) { grip(seat) }
            .overlay(alignment: .top) { if index > 0, !held { Hairline(inset: 0) } }
            .background(held ? look.palette.raised : .clear, in: .rect(cornerRadius: 16))
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { order.height = $0 }
            .offset(y: held ? order.offset : 0)
            .zIndex(held ? 1 : 0)
            .animation(held ? nil : .snappy(duration: 0.2), value: order.seats.map(\.id))
            .contextMenu { remove(seat) }
            .accessibilityElement(children: .combine)
            .accessibilityValue("Answers number \(index + 1)")
            .accessibilityAction(named: "Move up") { move(seat.id, to: index - 1) }
            .accessibilityAction(named: "Move down") { move(seat.id, to: index + 1) }
            .accessibilityActions { remove(seat) }
    }

    private func grip(_ seat: Seated) -> some View {
        Image(systemName: "line.3.horizontal").font(.system(size: 17)).foregroundStyle(look.palette.mute)
            .frame(width: 44, height: 44).contentShape(.rect)
            .padding(.trailing, -12)
            .gesture(
                DragGesture(coordinateSpace: .global)
                    .onChanged { order.drag(seat.id, by: $0.translation.height) }
                    .onEnded { _ in if let place = order.drop() { run { await app.seat(seat.id, at: place, in: chat) } } })
    }

    @ViewBuilder private func remove(_ seat: Seated) -> some View {
        if order.seats.count > GroupSize.fewest {
            Button("Remove \(seat.name)", systemImage: "minus.circle", role: .destructive) {
                run { await app.unseat(seat.id, from: chat) }
            }
        }
    }

    private var mute: some View {
        let on = Binding(
            get: { row?.about.muted ?? false },
            set: { on in if let row { Task { await app.move(row, .mute(on: on)) } } })
        return HStack(spacing: 12) {
            Image(systemName: "bell").font(.system(size: 17)).frame(width: 22)
            Text("Mute").ui(16, .medium, look)
            Spacer()
            Toggle("Mute", isOn: on).labelsHidden().tint(look.palette.green)
        }
        .foregroundStyle(look.palette.foreground)
        .padding(.horizontal, 16).frame(minHeight: 54)
        .background(look.palette.card, in: .rect(cornerRadius: 16))
        .padding(.top, 16)
    }

    private func note(_ text: String) -> some View {
        Text(text).ui(14, .regular, look).foregroundStyle(look.palette.mute)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 4).padding(.top, 9)
    }

    private func startRenaming() {
        name = chat.title
        renaming = true
    }

    private func rename() {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let row, !name.isEmpty, name != row.title else { return }
        Task { await app.move(row, .rename(name: name)) }
    }

    private func move(_ bot: String, to place: Int) {
        guard order.seats.indices.contains(place) else { return }
        run { await app.seat(bot, at: place, in: chat) }
    }

    /// Makes a change; when it can't be made, says why and shows the bots as they are.
    private func run(_ change: @escaping () async -> String?) {
        Task {
            problem = await change()
            if problem != nil { order.show(chat.seats) }
        }
    }
}

/// The bots' order while one is dragged.
struct SeatOrder {
    private(set) var seats: [Seated] = []
    private(set) var dragged: String?
    private(set) var offset: CGFloat = 0
    var height: CGFloat = 60
    private var start = 0

    mutating func show(_ now: [Seated]) {
        if dragged == nil { seats = now }
    }

    /// The bot follows the finger, and the others make room once it is half over them.
    mutating func drag(_ id: String, by distance: CGFloat) {
        guard let at = seats.firstIndex(where: { $0.id == id }) else { return }
        if dragged != id { (dragged, start) = (id, at) }
        let place = min(max(start + Int((distance / height).rounded()), 0), seats.count - 1)
        if place != at { seats.insert(seats.remove(at: at), at: place) }
        offset = distance - CGFloat(place - start) * height
    }

    /// Lets go; its new place when that changed.
    mutating func drop() -> Int? {
        defer { (dragged, offset) = (nil, 0) }
        return seats.firstIndex { $0.id == dragged }.flatMap { $0 == start ? nil : $0 }
    }
}
