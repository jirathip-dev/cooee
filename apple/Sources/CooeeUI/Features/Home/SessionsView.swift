// Home. Live pins and active birds, cached idle rows and one unread dot per conversation.
import CooeeFFI
import SwiftUI

public struct SessionsView: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    @Bindable var app: AppModel
    private var compact: Bool { width == .compact }
    var opened: (SessionRow) -> Void = { _ in }

    public init(app: AppModel, opened: @escaping (SessionRow) -> Void = { _ in }) {
        self.app = app
        self.opened = opened
    }

    public var body: some View {
        VStack(spacing: 0) {
            if !(compact && app.search.visible) { bar }
            list
            if !compact {
                HStack {
                    settingsButton
                    Spacer()
                }.padding(.horizontal, 16).padding(.bottom, 10)
            }
        }
        .background(Backdrop())
    }

    private var list: some View {
        Group {
            if look.still {
                VStack(alignment: .leading, spacing: 0) { content }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                    .clipped()
            } else {
                SearchableHome(app: app, opened: opened) { content }
            }
        }
        .frame(maxHeight: .infinity, alignment: .top)
    }

    @ViewBuilder private var content: some View {
        if !app.isPaired {
            unpairedState
        } else {
            if let problem = app.problem {
                VStack(spacing: 10) {
                    Text(problem.hasPrefix("CooeeFFI.") ? "Couldn’t update chats" : problem)
                        .ui(14, .regular, look).foregroundStyle(look.palette.mute)
                    Button("Retry") { Task { await app.refresh() } }
                }.frame(maxWidth: .infinity).padding(20)
            } else if !app.hasLoadedHome && !look.still && app.sessions.personas.isEmpty && app.sessions.rows.isEmpty {
                VStack(spacing: 12) {
                    PortraitView(bird: PersonaBird(species: .galah, colorway: 0), height: 76, cue: .waiting)
                    Text("Loading chats…").foregroundStyle(look.palette.mute)
                }.frame(maxWidth: .infinity).padding(.top, 54)
            }
            if app.hasLoadedHome && app.sessions.rows.isEmpty && app.sessions.pinned.isEmpty && app.problem == nil {
                Text("No chats yet").foregroundStyle(look.palette.mute)
                    .frame(maxWidth: .infinity).padding(.top, 48)
            }
            if !app.sessions.pinned.isEmpty {
                PinnedStrip(pinned: app.sessions.pinned) { app.open($0) }
                    .padding(.top, 14)
                    .padding(.bottom, 18)
            }
            ForEach(app.sessions.rows, id: \.id) { row in
                Button {
                    app.open(row)
                    opened(row)
                } label: {
                    SessionRowView(row: row, selected: !compact && app.chat?.id == row.id)
                }
                .buttonStyle(.plain)
                .chatMenu(row, app: app, look: look)
            }
        }
    }

    private var unpairedState: some View {
        VStack(spacing: 14) {
            BirdView(bird: PersonaBird(species: .galah, colorway: 0), mood: .idle, size: 88)
            Text(app.problem == nil ? "Not paired yet" : "Server setup error")
                .ui(20, .semibold, look).foregroundStyle(look.palette.foreground)
            Text(app.problem ?? "Pair with your Mac by scanning a QR code, finding it nearby, or entering its address.")
                .ui(15, .regular, look)
                .foregroundStyle(app.problem == nil ? look.palette.mute : look.palette.red)
                .multilineTextAlignment(.center)
            ActionPill(title: "Pair with your Mac", symbol: "qrcode", prominent: true) {
                app.showPairing = true
            }
            .padding(.top, 6)
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 28)
        .padding(.top, 72)
    }

    private var hasSettingsBadge: Bool {
        app.settings.needsAttention
    }

    private var settingsButton: some View {
        Button { app.openSettings() } label: {
            Image(systemName: "gearshape").font(.system(size: 19, weight: .medium))
                .foregroundStyle(compact ? look.palette.foreground : look.palette.mute)
                .frame(width: 44, height: 44).contentShape(.circle)
                .overlay(alignment: .topTrailing) {
                    if hasSettingsBadge {
                        Circle().fill(look.palette.amber).frame(width: 8, height: 8).offset(x: -4, y: 4)
                    }
                }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Settings")
        .help("Settings")
    }

    private var bar: some View {
        HStack {
            if compact { settingsButton.surface(look, radius: 22, interactive: true) }
            Spacer()
            if !look.still && app.isPaired { SearchLauncher(app: app) }
            if look.still {
                plus
            } else if !app.sessions.personas.isEmpty {
                Menu {
                    ForEach(app.sessions.personas, id: \.id) { persona in
                        Button(persona.name) { app.newChat = persona }
                    }
                    Divider()
                    Button("New bot", systemImage: "bird") { Task { await app.makeBot() } }
                    if app.sessions.personas.count >= GroupSize.fewest {
                        Button("New group", systemImage: "person.2") { app.showNewGroup = true }
                    }
                } label: {
                    plus
                }
                .accessibilityLabel("New chat")
            }
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .padding(.horizontal, 16)
        .padding(.top, 8)
    }

    private var plus: some View {
        Image(systemName: "plus")
            .font(.system(size: 19, weight: .medium))
            .foregroundStyle(look.palette.foreground)
            .roundGlass(look, size: 44)
    }
}

/// The pinned birds.
internal struct PinnedStrip: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    let pinned: [PinnedBird]
    let tapped: (PinnedBird) -> Void

    var body: some View {
        let inset: CGFloat = width == .compact ? 14 : 8
        let gap: CGFloat = width == .compact ? 14 : 6
        let strip = HStack(alignment: .top, spacing: gap) {
            ForEach(pinned, id: \.persona.id) { bird in
                Button { tapped(bird) } label: {
                    cell(bird)
                        .containerRelativeFrame(.horizontal) { size, _ in
                            min(100, max(68, (size - 2 * inset - 2 * gap) / 3))
                        }
                }.buttonStyle(.plain)
            }
        }
        .padding(.horizontal, inset)
        if look.still {
            strip
        } else {
            ScrollView(.horizontal) {
                strip
            }
            .scrollIndicators(.hidden)
        }
    }

    private func cell(_ bird: PinnedBird) -> some View {
        VStack(spacing: 6) {
            PortraitView(bird: bird.persona.bird, mood: bird.mood, height: width == .compact ? 54 : 48)
                .overlay(alignment: .bottomTrailing) { badge(bird) }
            Text(bird.persona.name)
                .ui(13, .medium, look)
                .foregroundStyle(look.palette.foreground)
                .lineLimit(1)
        }
    }

    @ViewBuilder private func badge(_ bird: PinnedBird) -> some View {
        if bird.persona.chief {
            Image(systemName: "star.fill")
                .font(.system(size: 11, weight: .bold))
                .foregroundStyle(look.palette.foreground)
                .frame(width: 20, height: 20)
                .background(look.palette.card, in: .circle)
                .offset(x: 6, y: -4)
        }
    }
}

/// One chat's row.
internal struct SessionRowView: View {
    @Environment(\.look) private var look
    let row: SessionRow
    var selected = false
    /// A message found in it, in place of its last one.
    var hit: (words: AttributedString, time: String)?
    /// A chat found by its name shows no time or dot.
    var named = false

    var body: some View {
        HStack(spacing: 16) {
            if row.members.isEmpty {
                PortraitView(bird: row.bird, mood: row.mood, height: 32, still: row.mood == .idle)
            } else {
                StackedBirds(seats: row.members, size: 44).frame(width: 34, height: 32)
            }
            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline) {
                    Text(row.title).ui(16, .semibold, look).foregroundStyle(look.palette.foreground).lineLimit(1)
                    Spacer(minLength: 4)
                    if !named {
                        Text(hit?.time ?? row.time).ui(13, .regular, look).foregroundStyle(look.palette.mute).fixedSize()
                    }
                }
                HStack {
                    Text(hit?.words ?? AttributedString(row.last)).ui(15, .regular, look)
                        .foregroundStyle(row.tone == .fail && hit == nil ? look.palette.red : look.palette.mute)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    if row.about.unread, hit == nil, !named {
                        Circle().fill(look.palette.lead).frame(width: 9, height: 9).accessibilityLabel("Unread")
                    }
                }
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 13)
        .background(selected ? look.palette.card : .clear, in: .rect(cornerRadius: 15))
        .contentShape(.rect)
        .padding(.horizontal, 6)
    }
}
