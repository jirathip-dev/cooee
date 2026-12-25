import Foundation

/// Formatting helpers for rule dates and usage window reset countdowns.
internal enum PanelDates {
    static func shortDate(_ ms: UInt64) -> String {
        guard ms > 0 else { return "" }
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        return date.formatted(.dateTime.day().month(.abbreviated))
    }

    static func resetLabel(_ ms: UInt64?, now: Date = .now) -> String? {
        guard let ms, ms > 0 else { return nil }
        let secs = Int(Double(ms) / 1000 - now.timeIntervalSince1970)
        guard secs > 0 else { return "resets soon" }
        let days = secs / 86400
        let hours = (secs % 86400) / 3600
        let mins = (secs % 3600) / 60
        if days > 0 { return "resets in \(days)d \(hours)h" }
        if hours > 0 { return "resets in \(hours)h \(mins)m" }
        return "resets in \(max(1, mins))m"
    }
}
