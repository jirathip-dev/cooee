// Composer v2 voice note UI: `RecordingBar`, `HeldMic`, `LockedBar`, `UntranscribedBar`, `VoiceBubble`, and `Wave`
// matching `docs/design/composer-v2/README.md`.
import CooeeFFI
import SwiftUI

/// Shown in place of the composer bar while holding the mic button.
public struct RecordingBar: View {
    @Environment(\.look) private var look
    let clock: String
    let dragX: CGFloat

    public init(clock: String, dragX: CGFloat = 0) {
        self.clock = clock
        self.dragX = dragX
    }

    public var body: some View {
        HStack(spacing: 12) {
            Circle()
                .fill(look.palette.red)
                .frame(width: 9, height: 9)
            Text(clock)
                .ui(16, .medium, look)
                .foregroundStyle(look.palette.foreground)
                .monospacedDigit()
            Spacer()
            HStack(spacing: 4) {
                Image(systemName: "chevron.left").font(.system(size: 12, weight: .semibold))
                Text("Slide to cancel")
            }
            .ui(14, .regular, look)
            .foregroundStyle(look.palette.mute)
            .offset(x: min(0, dragX * 0.45))
            Spacer(minLength: 44)
        }
        .padding(.horizontal, 18)
        .frame(minHeight: 44)
        .surface(look, radius: 22)
    }
}

/// Elevated mic button while the owner holds and drags.
public struct HeldMic: View {
    @Environment(\.look) private var look
    let level: Float
    let dragY: CGFloat

    public init(level: Float, dragY: CGFloat = 0) {
        self.level = level
        self.dragY = dragY
    }

    public var body: some View {
        VStack(spacing: 8) {
            Image(systemName: "lock.open.fill")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(look.palette.mute)
                .padding(8)
                .surface(look, radius: 14)
                .offset(y: min(0, dragY * 0.35))
            ZStack {
                Circle()
                    .fill(look.palette.lead.opacity(0.24))
                    .frame(width: 56 + CGFloat(level) * 18, height: 56 + CGFloat(level) * 18)
                Image(systemName: "mic.fill")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundStyle(.white)
                    .frame(width: 52, height: 52)
                    .background(look.palette.lead, in: .circle)
            }
        }
    }
}

/// Shown in place of the composer bar once a recording is locked hands-free.
public struct LockedBar: View {
    @Environment(\.look) private var look
    let clock: String
    let bars: [Float]
    let cancel: () -> Void
    let stopToDraft: () -> Void
    let send: () -> Void

    public init(
        clock: String,
        bars: [Float],
        cancel: @escaping () -> Void,
        stopToDraft: @escaping () -> Void,
        send: @escaping () -> Void
    ) {
        self.clock = clock
        self.bars = bars
        self.cancel = cancel
        self.stopToDraft = stopToDraft
        self.send = send
    }

    public var body: some View {
        HStack(spacing: 10) {
            TrashButton(label: "Cancel voice note", action: cancel)

            HStack(spacing: 10) {
                Circle().fill(look.palette.red).frame(width: 8, height: 8)
                Text(clock)
                    .ui(15, .medium, look)
                    .foregroundStyle(look.palette.foreground)
                    .monospacedDigit()
                Wave(bars: bars.isEmpty ? Self.idleBars : bars, progress: 1, tint: look.palette.lead)
                    .frame(height: 22)
                Button(action: stopToDraft) {
                    Image(systemName: "stop.fill")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(look.palette.foreground)
                        .frame(width: 28, height: 28)
                        .background(look.palette.card, in: .circle)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Stop and edit")
            }
            .padding(.horizontal, 14)
            .frame(minHeight: 44)
            .surface(look, radius: 22)

            Button(action: send) {
                Image(systemName: "arrow.up")
                    .font(.system(size: 19, weight: .bold))
                    .foregroundStyle(.black)
                    .frame(width: 44, height: 44)
                    .background(look.palette.lead, in: .circle)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Send voice note")
        }
    }

    private static let idleBars: [Float] = [0.2, 0.45, 0.7, 0.35, 0.6, 0.85, 0.5, 0.3, 0.65, 0.4, 0.55, 0.25]
}

/// Shown in place of the composer bar when a recording couldn't be transcribed: discard, edit or retry.
internal struct UntranscribedBar: View {
    @Environment(\.look) private var look
    let seconds: UInt32
    let discard: () -> Void
    let edit: () -> Void
    let retry: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            TrashButton(label: "Discard voice note", action: discard)
            HStack(spacing: 10) {
                Text(voiceMmSs(seconds: seconds)).foregroundStyle(look.palette.foreground).monospacedDigit()
                Text("Not transcribed").foregroundStyle(look.palette.mute).lineLimit(1)
                Spacer(minLength: 0)
                Button("Edit", action: edit)
                    .foregroundStyle(look.palette.foreground)
                    .frame(minHeight: 44)
                    .accessibilityLabel("Edit voice note text")
            }
            .ui(15, .medium, look)
            .padding(.horizontal, 14)
            .surface(look, radius: 22)
            Button("Retry", action: retry)
                .ui(15, .semibold, look)
                .foregroundStyle(.black)
                .padding(.horizontal, 16)
                .frame(minHeight: 44)
                .background(look.palette.lead, in: .capsule)
                .accessibilityLabel("Retry transcription")
        }
        .buttonStyle(.plain)
    }
}

private struct TrashButton: View {
    @Environment(\.look) private var look
    let label: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: "trash")
                .font(.system(size: 17, weight: .medium))
                .foregroundStyle(look.palette.red)
                .roundGlass(look, size: 42)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}

/// Playable voice note rendered inside a user chat bubble (`voice-<N>s.m4a`).
public struct VoiceBubble: View {
    @Environment(\.look) private var look
    let seconds: UInt32
    let playing: Bool
    let progress: Double
    let transcript: String
    let toggle: () -> Void

    public init(seconds: UInt32, playing: Bool, progress: Double, transcript: String, toggle: @escaping () -> Void) {
        self.seconds = seconds
        self.playing = playing
        self.progress = progress
        self.transcript = transcript
        self.toggle = toggle
    }

    /// Formats `elapsed / total` (e.g. `0:04 / 0:12`) matching `docs/design/composer-v2/README.md`.
    public static func clockText(seconds: UInt32, progress: Double) -> String {
        let clamped = min(1, max(0, progress))
        let elapsed = min(seconds, UInt32((Double(seconds) * clamped).rounded(.down)))
        return "\(voiceMmSs(seconds: elapsed)) / \(voiceMmSs(seconds: seconds))"
    }

    private var clampedProgress: Double { min(1, max(0, progress)) }

    public var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                Button(action: toggle) {
                    Image(systemName: playing ? "pause.fill" : "play.fill")
                        .font(.system(size: 14, weight: .bold))
                        .foregroundStyle(.white)
                        .frame(width: 34, height: 34)
                        .background(look.palette.lead, in: .circle)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(playing ? "Pause voice note" : "Play voice note")

                VStack(alignment: .leading, spacing: 4) {
                    Wave(bars: Self.sampleBars, progress: clampedProgress, tint: look.palette.lead)
                        .frame(width: 140, height: 22)
                    Text(Self.clockText(seconds: seconds, progress: clampedProgress))
                        .ui(12, .medium, look)
                        .foregroundStyle(look.palette.mute)
                        .monospacedDigit()
                }
            }
            if !transcript.isEmpty {
                Rectangle()
                    .fill(look.palette.edge)
                    .frame(height: 0.5)
                Text(transcript)
                    .ui(15, .regular, look)
                    .foregroundStyle(look.palette.foreground)
                    .textSelection(.enabled)
            }
        }
    }

    private static let sampleBars: [Float] = [
        0.25, 0.5, 0.8, 0.4, 0.9, 0.65, 0.35, 0.75, 0.55, 0.95, 0.45, 0.7, 0.3, 0.6, 0.85, 0.5, 0.4, 0.65, 0.3, 0.45,
    ]
}

/// Compact vertical bar waveform used in locked recording and voice note bubbles.
public struct Wave: View {
    @Environment(\.look) private var look
    let bars: [Float]
    let progress: Double
    let tint: Color

    public init(bars: [Float], progress: Double, tint: Color) {
        self.bars = bars
        self.progress = progress
        self.tint = tint
    }

    public var body: some View {
        GeometryReader { geo in
            let count = max(1, bars.count)
            let spacing: CGFloat = 2.5
            let barWidth = max(2, (geo.size.width - spacing * CGFloat(count - 1)) / CGFloat(count))
            let played = Int((min(1, max(0, progress)) * Double(count)).rounded(.down))
            HStack(alignment: .center, spacing: spacing) {
                ForEach(Array(bars.enumerated()), id: \.offset) { index, value in
                    let filled = index < played
                    RoundedRectangle(cornerRadius: barWidth / 2)
                        .fill(filled ? tint : look.palette.mute.opacity(0.4))
                        .frame(width: barWidth, height: max(4, geo.size.height * CGFloat(max(0.12, min(1, value)))))
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .center)
        }
    }
}
