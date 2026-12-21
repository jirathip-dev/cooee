// Home & Lock Screen Widgets (`NeedsWidget`, `RunningWidget`, `GlanceWidget`) + Live Activity bundle.
import CooeeUI
import SwiftUI
import WidgetKit

@main
internal struct CooeeWidgets: WidgetBundle {
    internal var body: some Widget {
        NeedsWidget()
        RunningWidget()
        GlanceWidget()
        LiveActivityWidget()
    }
}

internal struct GlanceEntry: TimelineEntry {
    internal let date: Date
    internal let cache: GlanceCache?

    internal var glance: SurfaceGlance {
        SurfaceGlance(
            cache ?? GlanceCache(glance: CachedSnapshot(), personas: [], host: ""),
            now: UInt64(max(0, date.timeIntervalSince1970 * 1000))
        )
    }

    internal static var now: GlanceEntry {
        GlanceEntry(date: .now, cache: GlanceCache.readShared())
    }
}

internal struct GlanceProvider: TimelineProvider {
    internal func placeholder(in context: Context) -> GlanceEntry {
        GlanceEntry(date: .now, cache: nil)
    }

    internal func getSnapshot(in context: Context, completion: @escaping (GlanceEntry) -> Void) {
        completion(.now)
    }

    internal func getTimeline(in context: Context, completion: @escaping (WidgetKit.Timeline<GlanceEntry>) -> Void) {
        completion(WidgetKit.Timeline(entries: [.now], policy: .after(.now.addingTimeInterval(15 * 60))))
    }
}

internal struct WidgetCard<Content: View>: View {
    @ViewBuilder internal let content: Content

    internal var body: some View {
        content
            .surfaceLook()
            .containerBackground(.background, for: .widget)
    }
}

internal struct NeedsWidget: Widget {
    internal var body: some WidgetConfiguration {
        StaticConfiguration(kind: "needs", provider: GlanceProvider()) { entry in
            WidgetCard { NeedsWidgetContent(glance: entry.glance) }
        }
        .configurationDisplayName("Needs you")
        .description("The asks and blocked lanes waiting on you. A tap opens the top one.")
        .supportedFamilies([.systemSmall, .accessoryInline, .accessoryCircular, .accessoryRectangular])
    }
}

internal struct NeedsWidgetContent: View {
    @Environment(\.widgetFamily) private var family
    internal let glance: SurfaceGlance

    internal var body: some View {
        Group {
            switch family {
            case .accessoryInline:
                Text("\(glance.needs.count) need you")
            case .accessoryCircular:
                LockCircle(glance.needs.count)
            case .accessoryRectangular:
                LockRect(glance.top)
            default:
                NeedsSmall(glance)
            }
        }
        .widgetURL(glance.top?.url)
    }
}

internal struct RunningWidget: Widget {
    internal var body: some WidgetConfiguration {
        StaticConfiguration(kind: "running", provider: GlanceProvider()) { entry in
            WidgetCard {
                RunningSmall(entry.glance)
                    .widgetURL(entry.glance.running.first?.url)
            }
        }
        .configurationDisplayName("Running")
        .description("The turns and lanes running, with their clocks.")
        .supportedFamilies([.systemSmall])
    }
}

internal struct GlanceWidget: Widget {
    internal var body: some WidgetConfiguration {
        StaticConfiguration(kind: "glance", provider: GlanceProvider()) { entry in
            WidgetCard { GlanceLarge(entry.glance) }
        }
        .configurationDisplayName("cooee")
        .description("What needs you over what runs. Each row opens its thread or ask.")
        .supportedFamilies([.systemLarge])
    }
}
