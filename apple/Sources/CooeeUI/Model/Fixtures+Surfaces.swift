// Wave 9 `SurfaceService` conformance & sample fixtures for `FixtureService` (Widgets, Live Activity,
// Mac Notch Island, Menu Bar, Share Extension, and APNs push).
import CooeeFFI
import Foundation

extension Fixtures {
    /// Sample glance snapshot matching `docs/design/notch-island` and `docs/design/native-surfaces`.
    public static func sampleGlance(now: UInt64 = UInt64(Date.now.timeIntervalSince1970 * 1000)) -> GlanceOverview {
        GlanceOverview(
            at: now,
            asks: [
                GlanceItem(
                    thread: "t-researcher",
                    title: "Kestrel filings",
                    persona: "researcher",
                    name: "Researcher",
                    line: "Allow fetch on sec.gov?",
                    since: now > 720_000 ? now - 720_000 : 0,
                    request: GlancePending(
                        item: 42,
                        tool: "fetch https://www.sec.gov/Archives/edgar/data/kestrel-10q.htm",
                        options: [
                            GlanceOption(id: "always", name: "Always allow fetch on sec.gov", kind: "allow_always"),
                            GlanceOption(id: "deny", name: "Deny", kind: "reject_once"),
                            GlanceOption(id: "allow", name: "Allow", kind: "allow_once"),
                        ]
                    ),
                    tools: nil
                )
            ],
            blocked: [],
            running: [
                GlanceItem(
                    thread: "t-analyst",
                    title: "Export for Kestrel",
                    persona: "analyst",
                    name: "Analyst",
                    line: "Comparing Q3 deck revenue against GAAP 10-Q tables…",
                    since: now > 134_000 ? now - 134_000 : 0,
                    request: nil,
                    tools: 6
                ),
                GlanceItem(
                    thread: "t-planner",
                    title: "Release cut",
                    persona: "planner",
                    name: "Planner",
                    line: "Checking staging promotion blockers…",
                    since: now > 45_000 ? now - 45_000 : 0,
                    request: nil,
                    tools: 2
                ),
            ]
        )
    }

    /// Sample `GlanceCache` populated from `Fixtures.sessions` and `sampleGlance()`.
    public static func sampleGlanceCache(now: UInt64 = UInt64(Date.now.timeIntervalSince1970 * 1000)) -> GlanceCache {
        let overview = sampleGlance(now: now)
        let personas = sessions.personas.map(CachedPersona.init)
        let threads = sessions.rows.map { row in
            CachedGlanceRow(
                thread: row.id,
                title: row.title,
                persona: row.persona,
                name: row.title,
                line: row.last,
                since: row.at ?? now
            )
        }
        return GlanceCache(
            glance: CachedSnapshot(overview),
            personas: personas,
            threads: threads,
            host: "studio.local"
        )
    }
}

extension FixtureService: SurfaceService {
    public func glance() async throws -> GlanceOverview {
        Fixtures.sampleGlance()
    }

    public func island(present: Bool) async throws -> GlanceOverview {
        present ? Fixtures.sampleGlance() : GlanceOverview(at: 0, asks: [], blocked: [], running: [])
    }

    public func registerApns(token: String, env: ApnsEnvironment?) async throws -> String {
        "alerts on"
    }

    public func unregisterApns(token: String, env: ApnsEnvironment?) async throws -> String {
        "alerts off"
    }

    public func registerActivity(token: String, activity: String?, env: ApnsEnvironment?) async throws -> String {
        "live activity on"
    }

    public func pushEndpoints() async throws -> [String] {
        ["apns:fixture-device"]
    }

    public func pushTest() async throws -> String {
        "test alert sent"
    }
}
