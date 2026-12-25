// Full-screen live voice call overlay: 3D VoiceBird + Rust WGSL WaveformView, live transcript
// with speaking-line cursor, active tool dot, and Liquid Glass Mute / Speaker / Thread / End dock.
import CooeeFFI
import SwiftUI

public struct CallScreen: View {
    @Environment(\.look) private var look
    @Bindable var call: CallModel
    let persona: PersonaCard?
    let title: String

    public init(call: CallModel, persona: PersonaCard?, title: String) {
        self.call = call
        self.persona = persona
        self.title = title
    }

    public var body: some View {
        VStack(spacing: 18) {
            header
            Spacer(minLength: 8)
            stage
            transcriptPane
            Spacer(minLength: 8)
            controls
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 18)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Backdrop())
    }

    private var header: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(persona?.name ?? title)
                    .ui(20, .semibold, look)
                    .foregroundStyle(look.palette.foreground)
                callClock
            }
            Spacer()
            Button { call.minimize() } label: {
                Image(systemName: "chevron.down")
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundStyle(look.palette.foreground)
                    .roundGlass(look, size: 40)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Minimize call")
        }
    }

    @ViewBuilder private var callClock: some View {
        if let started = call.startedAt, !look.still {
            TimelineView(.periodic(from: started, by: 1)) { ctx in
                let secs = UInt32(max(0, Int(ctx.date.timeIntervalSince(started))))
                Text("\(statusLabel) · \(voiceMmSs(seconds: secs))")
                    .ui(14, .regular, look)
                    .foregroundStyle(look.palette.mute)
                    .monospacedDigit()
            }
        } else {
            Text(statusLabel)
                .ui(14, .regular, look)
                .foregroundStyle(look.palette.mute)
        }
    }

    private var statusLabel: String {
        if call.muted { return "Muted" }
        if call.snapshot.playing { return "Speaking" }
        if call.transcribing { return "Transcribing" }
        if call.sending { return "Thinking" }
        if call.snapshot.speaking { return "Listening" }
        return "In call"
    }

    private var stage: some View {
        VStack(spacing: 10) {
            if let persona {
                BirdView(
                    bird: persona.bird,
                    mood: call.mood,
                    size: 168,
                    audioLevel: call.audioLevel,
                    interactive: true
                )
            }
            WaveformView(
                bird: persona?.bird ?? PersonaBird(species: .galah, colorway: 0),
                mood: call.mood,
                audioLevel: call.audioLevel
            )
            .frame(maxWidth: 300)
            .frame(height: 54)
        }
    }

    private var transcriptPane: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(call.transcript.suffix(3)) { line in
                Text(line.text)
                    .ui(15, line.fromYou ? .medium : .regular, look)
                    .foregroundStyle(line.fromYou ? look.palette.foreground : look.palette.mute)
                    .lineLimit(3)
                    .frame(maxWidth: .infinity, alignment: line.fromYou ? .trailing : .leading)
            }
            if !call.speakingLine.isEmpty {
                Text("\(call.speakingLine)▍")
                    .ui(16, .medium, look)
                    .foregroundStyle(look.palette.foreground)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let tool = call.activeTool {
                HStack(spacing: 6) {
                    Circle().fill(look.palette.cyan).frame(width: 7, height: 7)
                    Text(tool).ui(13, .medium, look).foregroundStyle(look.palette.mute)
                }
            }
            if let problem = call.snapshot.failure ?? call.error ?? call.modelNote {
                Text(problem)
                    .ui(13, .regular, look)
                    .foregroundStyle(look.palette.amber)
                    .lineLimit(2)
            }
        }
        .frame(maxWidth: 520, alignment: .leading)
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .surface(look, radius: 18)
    }

    private var controls: some View {
        HStack(spacing: 18) {
            dockButton(
                icon: call.muted ? "mic.slash.fill" : "mic.fill",
                label: call.muted ? "Unmute" : "Mute",
                active: call.muted
            ) {
                Task { await call.toggleMute() }
            }
            dockButton(
                icon: call.speaker ? "speaker.wave.2.fill" : "speaker.fill",
                label: call.speaker ? "Speaker" : "Earpiece",
                active: call.speaker
            ) {
                Task { await call.toggleSpeaker() }
            }
            dockButton(icon: "message.fill", label: "Thread", active: false) {
                call.minimize()
            }
            Button { Task { await call.end() } } label: {
                Image(systemName: "phone.down.fill")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundStyle(.white)
                    .frame(width: 58, height: 58)
                    .background(look.palette.red, in: .circle)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("End call")
        }
        .padding(.bottom, 6)
    }

    private func dockButton(icon: String, label: String, active: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 20, weight: .medium))
                .foregroundStyle(active ? look.palette.lead : look.palette.foreground)
                .roundGlass(look, size: 54)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}

/// Compact pill displayed in `ChatView` while a call is active and minimized.
public struct CallBanner: View {
    @Environment(\.look) private var look
    @Bindable var call: CallModel
    let title: String

    public init(call: CallModel, title: String) {
        self.call = call
        self.title = title
    }

    public var body: some View {
        HStack(spacing: 10) {
            Circle().fill(look.palette.green).frame(width: 8, height: 8)
            Text("Return to call · \(title)")
                .ui(14, .semibold, look)
                .foregroundStyle(look.palette.foreground)
                .lineLimit(1)
            Spacer()
            Button { Task { await call.end() } } label: {
                Text("End")
                    .ui(13, .semibold, look)
                    .foregroundStyle(look.palette.red)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 9)
        .surface(look, radius: 18, interactive: true)
        .contentShape(.rect)
        .onTapGesture { call.reopen() }
    }
}

/// Presents `CallScreen` over a chat when `call.active && !call.minimized`.
public struct CallCoverModifier: ViewModifier {
    @Environment(\.look) private var look
    @Bindable var call: CallModel
    let persona: PersonaCard?
    let title: String

    private var presented: Binding<Bool> {
        Binding(
            get: { call.active && !call.minimized },
            set: { showing in if !showing, call.active { call.minimize() } }
        )
    }

    public func body(content: Content) -> some View {
        #if os(iOS)
            content.fullScreenCover(isPresented: presented) {
                CallScreen(call: call, persona: persona, title: title)
                    .environment(\.look, look)
            }
        #else
            content.sheet(isPresented: presented) {
                CallScreen(call: call, persona: persona, title: title)
                    .environment(\.look, look)
                    .frame(minWidth: 420, minHeight: 540)
            }
        #endif
    }
}
