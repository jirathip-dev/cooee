// Sessions / Home (#716 design, `docs/design/v1` sessions-390): ⚙ (the menu) left and + (new chat) right, the
// pinned birds (76 pt, Chief's star, a dot while one has unread chats), then one row per chat: its live bird, its
// name, its last line toned by state, its time and one unread dot.
import CooeeFFI
import SwiftUI

public struct SessionsView: View {
    @Environment(\.look) private var look
    @Bindable var app: AppModel
    var opened: (SessionRow) -> Void = { _ in }

    public init(app: AppModel, opened: @escaping (SessionRow) -> Void = { _ in }) {
        self.app = app
        self.opened = opened
    }

    public var body: some View {
        Group {
            if look.still {
                content
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                    .clipped()
            } else {
                ScrollView {
                    content
                }
                .scrollIndicators(.hidden)
                .refreshable { await app.refresh() }
            }
        }
        .background(Backdrop())
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: 0) {
            bar
            if !app.isPaired {
                unpairedState
            } else {
                if !app.sessions.pinned.isEmpty {
                    PinnedStrip(pinned: app.sessions.pinned) { app.open($0) }
                        .padding(.top, 22)
                        .padding(.bottom, 26)
                }
                LazyVStack(spacing: 0) {
                    ForEach(app.sessions.rows, id: \.id) { row in
                        Button {
                            app.open(row)
                            opened(row)
                        } label: {
                            SessionRowView(row: row)
                        }
                        .buttonStyle(.plain)
                    }
                }
                if let problem = app.problem {
                    Text(problem).ui(14, .regular, look).foregroundStyle(look.palette.red).padding(20)
                }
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
        app.settingsModel.needsSignInCount > 0 || app.settingsModel.pendingApprovalsCount > 0
    }

    private var bar: some View {
        HStack {
            if look.still {
                glyph("gearshape", terminal: "[g]")
            } else {
                Button { app.openSettings() } label: {
                    glyph("gearshape", terminal: "[g]")
                        .overlay(alignment: .topTrailing) {
                            if hasSettingsBadge {
                                Circle().fill(look.palette.amber).frame(width: 9, height: 9).offset(x: -2, y: 2)
                            }
                        }
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Settings")
            }
            Spacer()
            if look.still {
                glyph("plus", terminal: "[+]")
            } else if !app.sessions.personas.isEmpty {
                Menu {
                    ForEach(app.sessions.personas, id: \.id) { persona in
                        Button(persona.name) { app.newChat = persona }
                    }
                } label: {
                    glyph("plus", terminal: "[+]")
                }
                .accessibilityLabel("New chat")
            }
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .padding(.horizontal, 16)
        .padding(.top, 8)
    }

    @ViewBuilder private func glyph(_ symbol: String, terminal: String) -> some View {
        if look.mode == .terminal {
            Text(terminal).ui(17, .semibold, look).foregroundStyle(look.palette.lead).frame(height: 44)
        } else {
            Image(systemName: symbol)
                .font(.system(size: 19, weight: .medium))
                .foregroundStyle(look.palette.foreground)
                .roundGlass(look, size: 44)
        }
    }
}

/// The pinned birds.
internal struct PinnedStrip: View {
    @Environment(\.look) private var look
    let pinned: [PinnedBird]
    let tapped: (PinnedBird) -> Void

    var body: some View {
        let strip = HStack(alignment: .top, spacing: 18) {
            ForEach(pinned, id: \.persona.id) { bird in
                Button { tapped(bird) } label: { cell(bird) }.buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 26)
        if look.still {
            strip
        } else {
            ScrollView(.horizontal) { strip }.scrollIndicators(.hidden)
        }
    }

    private func cell(_ bird: PinnedBird) -> some View {
        VStack(spacing: 6) {
            BirdView(bird: bird.persona.bird, mood: bird.mood, size: 76)
                .overlay(alignment: .bottomTrailing) { badge(bird) }
            Text(bird.persona.name)
                .ui(15, .medium, look)
                .foregroundStyle(look.palette.foreground)
                .lineLimit(1)
        }
        .frame(width: 92)
    }

    @ViewBuilder private func badge(_ bird: PinnedBird) -> some View {
        if bird.persona.chief {
            Image(systemName: "star.fill")
                .font(.system(size: 11, weight: .bold))
                .foregroundStyle(.white)
                .frame(width: 22, height: 22)
                .background(look.palette.amber, in: .circle)
                .offset(x: 6, y: -4)
        } else if bird.unread > 0 {
            Circle()
                .fill(bird.mood == .needsYou ? look.palette.red : look.palette.amber)
                .frame(width: 10, height: 10)
                .offset(x: 2, y: -6)
        }
    }
}

/// One chat's row.
internal struct SessionRowView: View {
    @Environment(\.look) private var look
    let row: SessionRow

    var body: some View {
        HStack(spacing: 14) {
            BirdView(bird: row.bird, mood: row.mood, size: 44)
            VStack(alignment: .leading, spacing: 3) {
                Text(row.title).ui(16, .semibold, look).foregroundStyle(look.palette.foreground)
                Text(row.last)
                    .ui(14, .regular, look)
                    .foregroundStyle(look.palette.color(row.tone))
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            Text(Clock.since(row.at)).ui(14, .regular, look).foregroundStyle(look.palette.mute)
            if row.unseen > 0 {
                Circle().fill(look.palette.foreground).frame(width: 8, height: 8).accessibilityLabel("Unread")
            }
            Image(systemName: "chevron.right").font(.system(size: 13, weight: .semibold))
                .foregroundStyle(look.palette.mute)
        }
        .padding(.horizontal, 30)
        .padding(.vertical, 13)
        .contentShape(.rect)
    }
}
