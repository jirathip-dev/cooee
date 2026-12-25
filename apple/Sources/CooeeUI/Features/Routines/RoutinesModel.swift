// What one bot does on its own. The bot panel holds it and fills it when the panel loads.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class RoutinesModel {
    public internal(set) var rows: [RoutineItem] = []
    public var problem: String?
    /// The routine whose sheet is open.
    public var open: RoutineEditor?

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

    /// Opens a new routine's sheet, made in chat `thread`.
    public func add(thread: String, bot: String) async {
        await show(thread: thread, bot: bot) { try await $0.newRoutine(thread: thread) }
    }

    public func edit(_ routine: RoutineItem, bot: String) async {
        await show(thread: nil, bot: bot) { try await $0.routine(id: routine.id) }
    }

    private func show(
        thread: String?, bot: String, read: (RoutineService) async throws -> RoutineSheet
    ) async {
        guard let service, open == nil else { return }
        do {
            let sheet = try await read(service)
            problem = nil
            open = RoutineEditor(sheet: sheet, thread: thread, bot: bot, service: service) { [weak self] done in
                if done { self?.open = nil }
                await self?.reload()
            }
        } catch {
            problem = error.localizedDescription
        }
    }
}
