import Foundation

/// Formatting helpers for rule dates.
internal enum PanelDates {
    static func shortDate(_ ms: UInt64) -> String {
        guard ms > 0 else { return "" }
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        return date.formatted(.dateTime.day().month(.abbreviated))
    }
}
