import CooeeFFI
import SwiftUI

/// A landing requires a newly committed reply and an explicit successful end to a live turn.
/// A history page, an approval pause, a stop, or an empty success can never create one.
struct ReplyProgress: Equatable {
    var state: String
    var reply: UInt64?
    var failed: Bool
    var working: Bool { state == "working" || state == "connecting" }

    @MainActor init(chat: ChatModel) {
        state = chat.turn.state
        failed = chat.problem != nil
        reply = chat.items.last { item in
            if case let .agent(text) = item.body { return !text.isEmpty }
            return false
        }?.id
    }

    init(state: String, reply: UInt64?, failed: Bool = false) {
        self.state = state
        self.reply = reply
        self.failed = failed
    }
}

struct ReplyTracker {
    private var before: UInt64?
    private var following = false
    private(set) var landing: UInt64?

    mutating func observe(_ signal: ReplyProgress) {
        if signal.working && !signal.failed {
            if !following { before = signal.reply }
            following = true
            landing = nil
        } else if following {
            following = false
            if signal.state == "done", !signal.failed, let id = signal.reply, id > (before ?? 0) {
                landing = id
            }
        } else if signal.failed || signal.state != "done" {
            landing = nil
        }
    }

    mutating func stop() {
        following = false
        landing = nil
    }
}

struct ChatActivity: View {
    @Environment(\.look) private var look
    @Environment(\.chatRoster) private var roster
    @Environment(\.accessibilityReduceMotion) private var reduced
    let chat: ChatModel
    @State private var tracker = ReplyTracker()

    private var step: String? {
        for item in chat.items.reversed() {
            if case .you = item.body { return nil }
            if case .tool(let kind, let subject, .running) = item.body {
                return [kind.word, subject].filter { !$0.isEmpty }.joined(separator: " ")
            }
        }
        return nil
    }

    var body: some View {
        let working = chat.turn.working
        let task = working ? step : nil
        let landed = tracker.landing != nil && !working && !reduced
        VStack(spacing: 0) {
            if working || landed {
                HStack(spacing: 9) {
                    let bird = chat.persona?.bird ?? roster.row?.bird ?? PersonaBird(species: .galah, colorway: 0)
                    PortraitView(bird: bird, mood: working ? .thinking : .idle, height: 28,
                        cue: landed ? .land : (task == nil ? .rest : .peck))
                    Text(landed ? "Done" : task ?? (chat.turn.state == "connecting" ? "Connecting…" : "Thinking…"))
                        .ui(14, .regular, look).foregroundStyle(look.palette.mute).lineLimit(1)
                    Spacer(minLength: 4)
                    if working {
                        Button {
                            tracker.stop()
                            Task { await chat.stop() }
                        } label: {
                            Image(systemName: "stop.fill").font(.system(size: 11))
                                .foregroundStyle(look.palette.background)
                                .frame(width: 26, height: 26).background(look.palette.foreground, in: .circle)
                                .frame(width: 44, height: 44).contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Stop response")
                    }
                }
                .frame(height: 44)
            }
        }
        .onChange(of: ReplyProgress(chat: chat), initial: true) { _, event in tracker.observe(event) }
        .task(id: tracker.landing) {
            guard tracker.landing != nil else { return }
            try? await Task.sleep(for: .milliseconds(1200))
            if !Task.isCancelled { tracker.stop() }
        }
    }
}
