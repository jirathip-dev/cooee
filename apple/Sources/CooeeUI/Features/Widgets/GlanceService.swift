import CooeeFFI

/// What widgets and the lock screen show.
public protocol GlanceService: ChatService {
    func glance() async throws -> GlanceOverview
}

extension CooeeClient: GlanceService {}
