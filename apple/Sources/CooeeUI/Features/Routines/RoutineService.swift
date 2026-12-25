import CooeeFFI
import Foundation

/// What a bot does on its own, and when.
public protocol RoutineService: ChatService {
    func setRoutinePaused(id: String, paused: Bool) async throws
    func deleteRoutine(id: String) async throws
    func newRoutine(thread: String) async throws -> RoutineSheet
    func createRoutine(thread: String, draft: RoutineDraft) async throws -> RoutineSheet
    func routine(id: String) async throws -> RoutineSheet
    func saveRoutine(id: String, draft: RoutineDraft, on: Bool) async throws -> RoutineSheet
    func routineKey(id: String) async throws -> String
}

extension CooeeClient: RoutineService {}
