import CooeeFFI
import SwiftUI

/// A thread without a persona still has Home's identity.
struct ChatRoster: Sendable {
    var row: SessionRow?
}

extension EnvironmentValues {
    @Entry var chatRoster: ChatRoster = ChatRoster()
}

struct ChatHeader: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.accessibilityReduceMotion) private var reduced
    @Environment(\.chatRoster) private var roster
    @State private var showDetails = false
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
        if chat.turn.working { return .working }
        return chat.waiting == nil ? .idle : .needsYou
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
        .sheet(isPresented: $showDetails) { details }
    }

    @ViewBuilder private var portraits: some View {
        if chat.isGroup {
            GroupPortraits(
                seats: chat.seats, height: height, taking: chat.taking?.member, waits: chat.turn.state == "blocked", cue: cue)
        } else {
            PortraitView(bird: chat.persona?.bird ?? roster.row?.bird ?? PersonaBird(species: .galah, colorway: 0),
                mood: mood, height: height, interactive: true, cue: cue)
        }
    }

    private func profile() {
        if let openPanel { openPanel() } else { showDetails = true }
    }

    private var details: some View {
        NavigationStack {
            List {
                Section("Conversation") { Text(chat.title) }
            }
            .navigationTitle(name)
            .toolbar { Button("Done") { showDetails = false } }
        }
        .presentationDetents([.medium, .large])
    }
}
