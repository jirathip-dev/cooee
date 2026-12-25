// Demo routines.
import CooeeFFI
import Foundation

private struct NoRoutine: LocalizedError {
    var errorDescription: String? { "This routine is gone." }
}

extension FixtureService: RoutineService {
    public func setRoutinePaused(id: String, paused: Bool) async throws {
        store.with { s in
            s.routineSheets[id]?.on = !paused
            for key in s.routines.keys {
                if let idx = s.routines[key]?.firstIndex(where: { $0.id == id }) { s.routines[key]?[idx].on = !paused }
            }
        }
    }

    public func deleteRoutine(id: String) async throws {
        store.with { s in
            s.routineSheets[id] = nil
            for key in s.routines.keys { s.routines[key]?.removeAll { $0.id == id } }
        }
    }

    public func newRoutine(thread: String) async throws -> RoutineSheet {
        RoutineSheet(
            id: "", draft: Fixtures.routineDraft(), on: true, next: "new routine", runs: [], url: nil,
            offers: [.webhook, .github, .mail])
    }

    public func createRoutine(thread: String, draft: RoutineDraft) async throws -> RoutineSheet {
        store.with { s in
            var made = RoutineSheet(
                id: "rt-\(s.routineSheets.count + 1)", draft: draft, on: true, next: "next run tomorrow at \(draft.time)",
                runs: [], url: nil, offers: [.webhook, .github, .mail])
            if draft.event == .webhook { made.url = "https://mac.example/hooks/in/\(made.id)" }
            s.routineSheets[made.id] = made
            s.routines[thread.replacingOccurrences(of: "t-", with: ""), default: []].append(Fixtures.routineRow(made))
            return made
        }
    }

    public func routine(id: String) async throws -> RoutineSheet {
        guard let sheet = store.with({ $0.routineSheets[id] }) else { throw NoRoutine() }
        return sheet
    }

    public func saveRoutine(id: String, draft: RoutineDraft, on: Bool) async throws -> RoutineSheet {
        try store.with { s in
            guard var sheet = s.routineSheets[id] else { throw NoRoutine() }
            sheet.draft = draft
            sheet.on = on
            sheet.url = draft.event == .webhook ? sheet.url ?? "https://mac.example/hooks/in/\(id)" : nil
            s.routineSheets[id] = sheet
            for key in s.routines.keys {
                if let idx = s.routines[key]?.firstIndex(where: { $0.id == id }) {
                    s.routines[key]?[idx] = Fixtures.routineRow(sheet)
                }
            }
            return sheet
        }
    }

    public func routineKey(id: String) async throws -> String { "5f1c9a7be2d04836" }
}

extension Fixtures {
    static func routineDraft(_ name: String = "", prompt: String = "", time: String = "9:00") -> RoutineDraft {
        RoutineDraft(
            name: name, agent: "chief", prompt: prompt, script: false, event: nil, repeat: .everyDay, time: time,
            days: [.mon], date: "2026-12-31", hours: 4, cron: "", repo: "", events: "")
    }

    static func routineRow(_ sheet: RoutineSheet) -> RoutineItem {
        let draft = sheet.draft
        let when =
            switch (draft.event, draft.repeat) {
            case (.webhook, _): "When a web request arrives"
            case (.github, _): "On \(draft.events) in \(draft.repo)"
            case (.mail, _): "When mail arrives"
            case (nil, .weekly): "\(draft.days.map(weekdayLabel(day:)).joined(separator: ", ")) at \(draft.time)"
            case (nil, _): "\(repeatLabel(repeat: draft.repeat)) at \(draft.time)"
            }
        return RoutineItem(id: sheet.id, name: draft.name, when: when, on: sheet.on, url: sheet.url, next: nil, opens: true)
    }

    static func sampleRoutineSheets() -> [String: RoutineSheet] {
        var filing = routineDraft("Weekly Kestrel filing check", prompt: "Look for new Kestrel filings and compare the revenue tables.")
        filing.repeat = .weekly
        var watch = routineDraft("Earnings webhook watch", prompt: "Read the numbers in the request and say what changed.")
        watch.event = .webhook
        var ferry = routineDraft("Ferry price watch", prompt: "Tell me when the morning ferry gets cheaper.")
        ferry.event = .webhook
        let morning = routineDraft(
            "Morning plan", prompt: "Look at my calendar and the weather, then list three things for today.", time: "7:30")
        let runs = [
            PastRun(when: "Today 7:30", said: "Done", failed: false),
            PastRun(when: "Yesterday 7:30", said: "Failed: calendar signed out", failed: true),
        ]
        let all = [
            ("rt-1", filing, true, "next run Monday at 9:00", [PastRun]()),
            ("rt-2", watch, false, "paused", []),
            ("rt-3", morning, true, "next run tomorrow at 7:30", runs),
            ("rt-4", ferry, false, "paused", []),
        ]
        return Dictionary(uniqueKeysWithValues: all.map { id, draft, on, next, runs in
            let url = draft.event == .webhook ? "https://mac.example/hooks/in/\(id)" : nil
            return (id, RoutineSheet(
                id: id, draft: draft, on: on, next: next, runs: runs, url: url, offers: [.webhook, .github, .mail]))
        })
    }

    static func sampleRoutines() -> [String: [RoutineItem]] {
        let sheets = sampleRoutineSheets()
        let rows = { (ids: [String]) in ids.compactMap { sheets[$0] }.map(routineRow) }
        return ["analyst": rows(["rt-1", "rt-2"]), "chief": rows(["rt-3", "rt-4"])]
    }
}
