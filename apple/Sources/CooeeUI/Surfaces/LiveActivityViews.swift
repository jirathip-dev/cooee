// Live Activity & Dynamic Island presentation views shared by the iOS widget extension and Mac notch island.
import CooeeFFI
import SwiftUI

/// Lock Screen Live Activity card: one tap target opening the thread/ask (no Allow/Deny buttons per q1310);
/// Stop button on running turns runs without Face ID (q1461).
public struct LiveActivityCard: View {
    @Environment(\.look) private var look
    private let activity: SurfaceActivity

    public init(_ activity: SurfaceActivity) { self.activity = activity }

    public var body: some View {
        let palette = look.palette
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 10) {
                BirdView(bird: activity.bird, mood: activity.mood, size: 40)
                VStack(alignment: .leading, spacing: 2) {
                    Text(activity.headline).ui(16, .semibold, look)
                    Text(activity.place).ui(13, .regular, look).foregroundStyle(palette.mute)
                }
                Spacer(minLength: 4)
                ClockText(activity: activity).ui(15, .semibold, look).monospacedDigit()
                    .foregroundStyle(activity.isAlert ? palette.red : palette.cyan)
            }
            Text(activity.line)
                .font(.system(size: 13, design: activity.asks ? .default : .monospaced))
                .lineLimit(2)
                .foregroundStyle(activity.asks ? palette.foreground : palette.mute)
            HStack(spacing: 8) {
                StateMark(isAlert: activity.isAlert, isRunning: activity.running)
                Text(activity.foot).ui(13, .medium, look)
                    .foregroundStyle(activity.asks ? palette.red : palette.foreground)
                if !activity.more.isEmpty { CountPill(text: activity.more) }
                Spacer(minLength: 4)
                if activity.running {
                    StopButton(thread: activity.thread)
                } else {
                    Image(systemName: "chevron.right").foregroundStyle(palette.mute)
                }
            }
        }
        .padding(16)
        .overlay(alignment: .leading) {
            if activity.asks { Rectangle().fill(palette.red).frame(width: 3).padding(.vertical, 18) }
        }
        .surface(look, radius: 26)
    }
}

/// Expanded Dynamic Island / Mac Notch Island running turn card.
public struct IslandExpanded: View {
    @Environment(\.look) private var look
    private let activity: SurfaceActivity

    public init(_ activity: SurfaceActivity) { self.activity = activity }

    public var body: some View {
        let palette = Palette.cooeeDark
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                BirdView(bird: activity.bird, mood: activity.mood, size: 44)
                VStack(alignment: .leading, spacing: 2) {
                    Text(activity.headline).ui(16, .semibold, look)
                    Text(activity.place).ui(13, .regular, look).foregroundStyle(palette.mute).lineLimit(1)
                }
                Spacer()
                ClockText(activity: activity).ui(22, .semibold, look).monospacedDigit()
                    .foregroundStyle(activity.isAlert ? palette.red : palette.cyan)
            }
            Text(activity.line)
                .font(.system(size: 13, design: .monospaced))
                .foregroundStyle(palette.mute)
                .lineLimit(2)
            HStack(spacing: 8) {
                StateMark(isAlert: activity.isAlert, isRunning: activity.running)
                Text(activity.running ? "\(activity.tools) tools" : activity.foot).ui(13, .medium, look)
                if !activity.more.isEmpty { CountPill(text: activity.more) }
                Spacer()
                if activity.running { StopButton(thread: activity.thread) }
            }
        }
        .modifier(IslandLook())
    }
}

/// Compact Dynamic Island leading bird mark.
public struct IslandMark: View {
    private let bird: PersonaBird
    private let mood: BirdMood

    public init(bird: PersonaBird, mood: BirdMood = .idle) {
        self.bird = bird
        self.mood = mood
    }

    public var body: some View {
        BirdView(bird: bird, mood: mood, size: 24).modifier(IslandLook())
    }
}

/// Compact Dynamic Island & Mac Notch trailing readout: running clock, red `ask`, or `replied`.
public struct IslandTrailing: View {
    @Environment(\.look) private var look
    private let activity: SurfaceActivity

    public init(_ activity: SurfaceActivity) { self.activity = activity }

    public var body: some View {
        let palette = Palette.cooeeDark
        Group {
            if activity.asks {
                Text("ask")
            } else if activity.isDone {
                Text("replied")
            } else {
                ClockText(activity: activity)
            }
        }
        .ui(14, .semibold, look)
        .monospacedDigit()
        .foregroundStyle(activity.isAlert ? palette.red : palette.cyan)
        .modifier(IslandLook())
    }
}
