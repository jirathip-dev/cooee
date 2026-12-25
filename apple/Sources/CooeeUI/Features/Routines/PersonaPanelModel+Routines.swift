import CooeeFFI
import Foundation

// The bot panel's routine calls.
extension PersonaPanelModel {
    public func toggleRoutine(_ routine: RoutineItem) async {
        guard let service else { return }
        do {
            try await service.setRoutinePaused(id: routine.id, paused: routine.on)
            await load()
        } catch {
            problem = error.localizedDescription
        }
    }

    public func deleteRoutine(_ routine: RoutineItem) async {
        guard let service else { return }
        do {
            try await service.deleteRoutine(id: routine.id)
            panel?.routines.removeAll { $0.id == routine.id }
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }
}
