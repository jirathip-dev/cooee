// Live Activity attributes and the Stop `LiveActivityIntent` (runs without opening the app and
// without Face ID per design decision q1461).
import AppIntents
import Foundation

#if os(iOS)
    import ActivityKit

    public typealias StopIntentBase = LiveActivityIntent

    /// The one Live Activity: its content state is pushed by the cooee hub.
    public struct CooeeActivity: ActivityAttributes {
        public typealias ContentState = ActivityShown

        public init() {}
    }
#else
    public typealias StopIntentBase = AppIntent
#endif

/// Stops a persona's running turn from the Dynamic Island, Live Activity, or Shortcuts without Face ID.
public struct StopTurnIntent: StopIntentBase {
    public static let title: LocalizedStringResource = "Stop the running turn"
    public static let description = IntentDescription("Stops a persona's running turn without opening cooee.")
    public static let authenticationPolicy = IntentAuthenticationPolicy.alwaysAllowed

    @Parameter(title: "Thread")
    public var thread: String?

    public init() {}

    public init(thread: String) {
        self.thread = thread
    }

    public func perform() async throws -> some IntentResult {
        let runtime = SurfaceRuntime.shared
        let running = runtime.cached()?.glance.running.first?.thread
        guard let stored = runtime.server(), let target = thread ?? running else {
            return .result()
        }
        let service = try runtime.service(for: stored)
        try await service.stop(thread: target)
        return .result()
    }
}

/// Exposes `CooeeUI` intents to the app target's `AppIntentsPackage`.
public struct UIIntents: AppIntentsPackage {}
