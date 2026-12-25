import CooeeFFI
import Foundation
import WidgetKit

extension AppModel {
    /// Writes the latest glance, personas, and recent threads to `glanceFolder` (the App Group container in the app)
    /// so Widgets, Live Activities, App Intents, and the Share Extension stay fresh.
    public func syncGlanceCache() async -> GlanceCache {
        let now = UInt64(Date.now.timeIntervalSince1970 * 1000)
        let snapshot: CachedSnapshot
        if let overview = try? await (service as? GlanceService)?.glance() {
            snapshot = CachedSnapshot(overview)
        } else {
            snapshot = derivedSnapshot(now: now)
        }
        let personas = sessions.personas.map(CachedPersona.init)
        let threads = sessions.rows.map { row in
            CachedGlanceRow(
                thread: row.id,
                title: row.title,
                persona: row.persona,
                name: sessions.personas.first(where: { $0.id == row.persona })?.name ?? row.title,
                line: row.last,
                since: row.at ?? now
            )
        }
        let host = service?.serverURL?.host() ?? ""
        let cache = GlanceCache(glance: snapshot, personas: personas, threads: threads, host: host)
        if let glanceFolder {
            try? cache.write(GlanceCache.file(in: glanceFolder))
            WidgetCenter.shared.reloadAllTimelines()
        }
        return cache
    }

    private func derivedSnapshot(now: UInt64) -> CachedSnapshot {
        let asks = sessions.rows.filter { $0.tone == .needs }.map { row in
            CachedGlanceRow(
                thread: row.id, title: row.title, persona: row.persona, name: row.title,
                line: row.last, since: row.at ?? now)
        }
        let running = sessions.rows.filter { $0.tone == .working }.map { row in
            CachedGlanceRow(
                thread: row.id, title: row.title, persona: row.persona, name: row.title,
                line: row.last, since: row.at ?? now)
        }
        return CachedSnapshot(time: now, asks: asks, blocked: [], running: running)
    }
}
