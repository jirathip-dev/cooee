import CooeeFFI
import Foundation

/// What a bot does on its own, and when.
public protocol RoutineService: ChatService {
    func setRoutinePaused(id: String, paused: Bool) async throws
    func deleteRoutine(id: String) async throws
}

extension CooeeClient: RoutineService {}
