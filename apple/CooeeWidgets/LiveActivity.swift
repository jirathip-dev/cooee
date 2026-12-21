// Live Activity & Dynamic Island widget backed by `CooeeActivity` and `LiveActivityCard`.
import ActivityKit
import CooeeUI
import SwiftUI
import WidgetKit

internal struct LiveActivityWidget: Widget {
    internal var body: some WidgetConfiguration {
        ActivityConfiguration(for: CooeeActivity.self) { context in
            LiveActivityCard(Self.activity(context.state))
                .surfaceLook()
                .activityBackgroundTint(.clear)
                .widgetURL(SurfaceRow.url(context.state.thread))
        } dynamicIsland: { context in
            let activity = Self.activity(context.state)
            return DynamicIsland {
                DynamicIslandExpandedRegion(.bottom) {
                    IslandExpanded(activity).surfaceLook()
                }
            } compactLeading: {
                IslandMark(bird: activity.bird, mood: activity.mood).surfaceLook()
            } compactTrailing: {
                IslandTrailing(activity).surfaceLook()
            } minimal: {
                IslandMark(bird: activity.bird, mood: activity.mood).surfaceLook()
            }
            .widgetURL(SurfaceRow.url(context.state.thread))
        }
    }

    private static func activity(_ shown: ActivityShown) -> SurfaceActivity {
        SurfaceActivity(
            shown,
            personas: GlanceEntry.now.cache?.personas ?? [],
            now: UInt64(max(0, Date.now.timeIntervalSince1970 * 1000))
        )
    }
}
