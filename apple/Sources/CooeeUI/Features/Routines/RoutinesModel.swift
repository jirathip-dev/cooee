// What one bot does on its own. The bot panel holds it and fills it when the panel loads.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class RoutinesModel {
    public internal(set) var rows: [RoutineItem] = []
    public var problem: String?

    @ObservationIgnored private let service: RoutineService?
    /// Loads the panel again after a change, for the next run the server works out.
    @ObservationIgnored var reload: () async -> Void = {}

    public init(service: RoutineService?) {
        self.service = service
    }

    public func toggle(_ routine: RoutineItem) async {
        guard let service else { return }
        do {
            try await service.setRoutinePaused(id: routine.id, paused: routine.on)
            problem = nil
            await reload()
        } catch {
            problem = error.localizedDescription
        }
    }

    public func delete(_ routine: RoutineItem) async {
        guard let service else { return }
        do {
            try await service.deleteRoutine(id: routine.id)
            rows.removeAll { $0.id == routine.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }
}
