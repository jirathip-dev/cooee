import CooeeFFI
import SwiftUI

/// A thread without a persona (including a group) still has Home's identity.
struct ChatRoster: Sendable {
    var row: SessionRow?
    var personas: [PersonaCard] = []

    var members: [PersonaBird] {
        (row?.members ?? []).compactMap { name in personas.first { $0.name == name }?.bird }
    }
}

extension EnvironmentValues {
    @Entry var chatRoster: ChatRoster = ChatRoster()
}

struct ChatHeader: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.accessibilityReduceMotion) private var reduced
    @Environment(\.chatRoster) private var roster
    @State private var showGroup = false
    let chat: ChatModel
    let back: (() -> Void)?
    let openPanel: (() -> Void)?
    let panelOpen: Bool
    let cue: BirdCue
    let reading: Bool

    private var height: CGFloat { width == .compact ? 62 : 56 }
    private var name: String { chat.persona?.name ?? chat.title }
    private var mood: BirdMood {
        if chat.turn.state == "blocked" { return .needsYou }
        return chat.turn.working ? .working : .idle
    }

    var body: some View {
        ZStack(alignment: .top) {
            VStack(spacing: -10) {
                portraits
                Button(action: profile) {
                    HStack(spacing: 6) {
                        Text(name).lineLimit(1).ui(width == .compact ? 15 : 14, .semibold, look)
                        if cue == .waiting { Text("Loading…").ui(13, .regular, look).foregroundStyle(look.palette.mute) }
                    }
                    .foregroundStyle(look.palette.foreground)
                    .padding(.horizontal, 14).padding(.vertical, 7)
                    .surface(look, radius: 22, interactive: true)
                    .frame(minHeight: 44).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Profile for \(name)")
                .opacity(reading && !reduced ? 0 : 1)
                .allowsHitTesting(!reading || reduced)
                .animation(reduced ? nil : .easeInOut(duration: 0.17), value: reading)
            }
            .padding(.horizontal, 54)
            .frame(maxWidth: .infinity)
            HStack {
                if let back {
                    Button(action: back) {
                        Image(systemName: "chevron.left").roundGlass(look, size: 44)
                    }.accessibilityLabel("Back")
                }
                Spacer()
                Button(action: profile) {
                    Image(systemName: panelOpen ? "sidebar.right" : "ellipsis")
                        .roundGlass(look, size: 44)
                }
                .accessibilityLabel("Chat details")
            }
            .font(.system(size: 17, weight: .semibold))
            .foregroundStyle(look.palette.foreground)
            .buttonStyle(.plain)
            .padding(.top, 10)
        }
        .padding(.top, 8).padding(.bottom, 8)
        .padding(.horizontal, 16)
        .sheet(isPresented: $showGroup) { details }
    }

    @ViewBuilder private var portraits: some View {
        let members = roster.members
        if members.count > 1 {
            HStack(alignment: .bottom, spacing: -8) {
                ForEach(Array(members.prefix(3).enumerated()), id: \.offset) { index, bird in
                    PortraitView(bird: bird, mood: mood, height: height * (index == 1 ? 0.72 : 0.63),
                        interactive: true, cue: cue)
                }
            }.frame(height: height, alignment: .bottom)
        } else {
            PortraitView(bird: chat.persona?.bird ?? roster.row?.bird ?? PersonaBird(species: .galah, colorway: 0),
                mood: mood, height: height, interactive: true, cue: cue)
        }
    }

    private func profile() {
        if let openPanel { openPanel() } else { showGroup = true }
    }

    private var details: some View {
        NavigationStack {
            List {
                Section("Conversation") { Text(chat.title) }
                if let members = roster.row?.members, !members.isEmpty {
                    Section("Members") {
                        ForEach(Array(members.enumerated()), id: \.offset) { _, member in Text(member) }
                    }
                }
            }
            .navigationTitle(name)
            .toolbar { Button("Done") { showGroup = false } }
        }
        .presentationDetents([.medium, .large])
    }
}
