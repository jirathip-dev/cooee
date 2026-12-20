// A card waiting on the owner: an approval (ask), a config change, a masked secret (Face ID), a run card
// (command, folder, what it touches, Approve / Deny with Face ID), a proposal or a thread pick. Answered, it shows
// its line instead of its buttons.
import CooeeFFI
import SwiftUI

internal struct AskCardView: View {
    @Environment(\.look) private var look
    let ask: AskCard
    let answer: (AskOption, String?) -> Void
    @State private var secret = ""

    private var p: Palette { look.palette }

    var body: some View {
        CardFrame(accent: accent, symbol: symbol, word: word, title: ask.title) {
            details
            if ask.waits { buttons } else if let line = ask.status ?? ask.picked { SettledLine(text: line, failed: ask.failed) }
        }
    }

    private var accent: Color {
        switch ask.kind {
        case .approval, .thread: p.askRed
        case .config: p.askTeal
        case .secret: p.askAmber
        case .run: p.foreground
        case .proposal: p.askGreen
        }
    }

    private var symbol: String {
        switch ask.kind {
        case .approval, .thread: "hand.raised.fill"
        case .config: "slider.horizontal.3"
        case .secret: "key.fill"
        case .run: "apple.terminal"
        case .proposal: "sparkles"
        }
    }

    private var word: String {
        switch ask.kind {
        case .approval: "ask"
        case .config: "config"
        case .secret: "secret"
        case .run: "run card"
        case .proposal: "proposal"
        case .thread: "pick a chat"
        }
    }

    @ViewBuilder private var details: some View {
        switch ask.kind {
        case .run:
            Text("$ " + ask.detail).font(.system(size: 16, design: .monospaced)).foregroundStyle(p.foreground)
                .padding(14).frame(maxWidth: .infinity, alignment: .leading)
                .background(p.background.opacity(0.6), in: .rect(cornerRadius: look.radius(14)))
            meta
        case .config:
            ForEach(Array(ask.detail.components(separatedBy: "\n").enumerated()), id: \.offset) { _, line in
                field(line)
            }
        case .secret:
            HStack {
                if look.still {
                    Text("••••••••••••").font(.system(size: 17, design: .monospaced)).foregroundStyle(p.mute)
                        .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    SecureField("Value", text: $secret).font(.system(size: 17, design: .monospaced))
                }
                Image(systemName: "faceid").foregroundStyle(p.mute)
            }
            .padding(14)
            .background(p.background.opacity(0.6), in: .rect(cornerRadius: look.radius(14)))
            Label("Sent to the app only, never to the agent", systemImage: "lock.fill")
                .ui(14, .regular, look).foregroundStyle(p.mute)
        default:
            if let sentence = ask.sentence { Text(sentence).ui(15, .regular, look).foregroundStyle(p.foreground) }
            Text(ask.detail).ui(15, .regular, look).foregroundStyle(p.mute)
            meta
        }
    }

    @ViewBuilder private var meta: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let folder = ask.folder { Text("in \(folder)") }
            if let why = ask.why { Text(why) }
            if ask.why == nil, !ask.paths.isEmpty { Text("touches \(ask.paths.joined(separator: ", "))") }
            if ask.outside { Text("outside its space").foregroundStyle(p.askRed) }
        }
        .ui(14, .regular, look).foregroundStyle(p.mute)
    }

    private func field(_ line: String) -> some View {
        let parts = line.split(separator: "=", maxSplits: 1).map { $0.trimmingCharacters(in: .whitespaces) }
        return HStack {
            Text(parts.first ?? "").foregroundStyle(p.mute)
            Spacer()
            Text(parts.count > 1 ? parts[1] : "").foregroundStyle(p.foreground)
        }
        .ui(16, .regular, look)
        .padding(14)
        .background(p.background.opacity(0.6), in: .rect(cornerRadius: look.radius(14)))
    }

    @ViewBuilder private var buttons: some View {
        let options = ask.options
        if ask.kind == .run, let approve = options.first, let deny = options.dropFirst().first {
            HStack(spacing: 12) {
                FilledButton(label: approve.label, tint: p.askGreen, faceId: approve.faceId) { answer(approve, nil) }
                TextButton(label: deny.label, tint: p.askRed) { answer(deny, nil) }
            }
        } else {
            VStack(spacing: 4) {
                ForEach(Array(options.enumerated()), id: \.element.id) { index, option in
                    button(option, first: index == 0)
                }
            }
        }
    }

    @ViewBuilder private func button(_ option: AskOption, first: Bool) -> some View {
        let value = ask.kind == .secret ? secret : nil
        if first {
            let label = ask.kind == .approval ? "\(option.label) · recommended" : option.label
            FilledButton(label: label, tint: primary, faceId: option.faceId) { answer(option, value) }
        } else {
            TextButton(label: option.label, tint: option.kind.hasPrefix("reject") ? p.askRed : p.askBlue) {
                answer(option, value)
            }
        }
    }

    private var primary: Color {
        switch ask.kind {
        case .config: p.askTeal
        case .secret: p.askAmber
        case .proposal: p.askGreen
        default: p.askBlue
        }
    }
}
