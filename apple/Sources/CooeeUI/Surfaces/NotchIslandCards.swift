// Subviews inside the expanded Mac notch panel: tab pills, running row, and inline approval card.
import SwiftUI

internal struct IslandTabsView: View {
    @Environment(\.look) private var look
    internal let tab: IslandTab
    internal let counts: [IslandTab: Int]
    internal let onPick: (IslandTab) -> Void

    internal var body: some View {
        let palette = Palette.cooeeDark
        HStack(spacing: 4) {
            ForEach(IslandTab.allCases, id: \.self) { each in
                Button { onPick(each) } label: {
                    HStack(spacing: 6) {
                        Text(each.rawValue)
                        if let count = counts[each], count > 0 {
                            Text("\(count)").foregroundStyle(each == .needs ? palette.red : palette.mute)
                        }
                    }
                    .ui(13, .semibold, look)
                    .foregroundStyle(each == tab ? palette.foreground : palette.mute)
                    .padding(.horizontal, 12)
                    .frame(height: 28)
                    .background(each == tab ? palette.card : .clear, in: .capsule)
                }
                .buttonStyle(.plain)
            }
            Spacer()
        }
    }
}

internal struct IslandRunningRow: View {
    @Environment(\.look) private var look
    internal let activity: SurfaceActivity
    internal let onOpen: () -> Void

    internal var body: some View {
        let palette = Palette.cooeeDark
        Button(action: onOpen) {
            HStack(spacing: 10) {
                BirdView(bird: activity.bird, mood: activity.mood, size: 28)
                Text(activity.headline).ui(14, .semibold, look)
                Text(activity.place).ui(13, .regular, look).foregroundStyle(palette.mute).lineLimit(1)
                Spacer()
                ClockText(activity: activity).ui(14, .semibold, look).monospacedDigit()
                    .foregroundStyle(activity.isAlert ? palette.red : palette.cyan)
            }
            .padding(.horizontal, 14)
            .frame(height: 44)
            .background(palette.background, in: .rect(cornerRadius: 14))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

internal struct IslandRequestCard: View {
    @Environment(\.look) private var look
    internal let activity: SurfaceActivity
    internal let request: CachedGlanceRequest
    internal let enabled: Bool
    internal let onAnswer: (String) -> Void

    internal var body: some View {
        let palette = Palette.cooeeDark
        IslandCard {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 10) {
                    BirdView(bird: activity.bird, mood: activity.mood, size: 40)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(activity.headline).ui(15, .semibold, look)
                        Text(activity.place).ui(12, .regular, look).foregroundStyle(palette.mute).lineLimit(1)
                    }
                    Spacer()
                    Text(activity.clock).ui(15, .semibold, look).monospacedDigit().foregroundStyle(palette.red)
                }
                Text(request.tool)
                    .font(.system(size: 13, design: .monospaced))
                    .foregroundStyle(palette.foreground.opacity(0.9))
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
                optionButtons
            }
        }
    }

    private var optionButtons: some View {
        let shown = Self.ordered(request.options)
        let first = shown.first
        let last = shown.count > 1 ? shown.last : nil
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: 6) { ForEach(shown) { button($0, primaryId: last?.id) } }
            VStack(alignment: .leading, spacing: 6) {
                ForEach(shown.dropFirst().dropLast()) { button($0, primaryId: last?.id) }
                HStack(spacing: 6) { ForEach([first, last].compactMap(\.self)) { button($0, primaryId: last?.id) } }
            }
        }
        .disabled(!enabled)
    }

    private func button(_ option: CachedGlanceOption, primaryId: String?) -> some View {
        let isMain = option.id == primaryId
        let palette = Palette.cooeeDark
        return Button { onAnswer(option.id) } label: {
            Text(option.name)
                .ui(13, .semibold, look)
                .lineLimit(1)
                .foregroundStyle(isMain ? Color.black : palette.foreground)
                .padding(.horizontal, 12)
                .frame(height: 30)
                .frame(minWidth: isMain ? 96 : nil)
                .background(isMain ? palette.foreground : palette.card, in: .capsule)
        }
        .buttonStyle(.plain)
    }

    internal static func ordered(_ options: [CachedGlanceOption]) -> [CachedGlanceOption] {
        let rank: (CachedGlanceOption) -> Int = { opt in
            opt.kind.hasPrefix("reject") ? 0 : opt.kind == "allow_once" ? 2 : 1
        }
        return options.enumerated()
            .sorted { (rank($0.element), $0.offset) < (rank($1.element), $1.offset) }
            .map(\.element)
    }
}
