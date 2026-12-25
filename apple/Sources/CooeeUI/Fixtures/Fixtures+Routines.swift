// Demo routines.
import CooeeFFI
import Foundation

extension FixtureService: RoutineService {
    public func setRoutinePaused(id: String, paused: Bool) async throws {
        store.with { s in
            for key in s.routines.keys {
                if let idx = s.routines[key]?.firstIndex(where: { $0.id == id }) { s.routines[key]?[idx].on = !paused }
            }
        }
    }

    public func deleteRoutine(id: String) async throws {
        store.with { s in for key in s.routines.keys { s.routines[key]?.removeAll { $0.id == id } } }
    }
}

extension Fixtures {
    public static func sampleRoutines() -> [String: [RoutineItem]] {
        [
            "analyst": [
                RoutineItem(id: "rt-1", name: "Weekly Kestrel filing check", when: "Mon 09:00", on: true, url: nil, next: "Mon 09:00"),
                RoutineItem(id: "rt-2", name: "Earnings webhook watch", when: "Webhook", on: false, url: "https://mac.local/hooks/kestrel", next: nil),
            ],
            "chief": [
                RoutineItem(id: "rt-3", name: "Monday renewals digest", when: "Mon 09:00", on: true, url: nil, next: "Mon 09:00"),
            ],
        ]
    }
}
