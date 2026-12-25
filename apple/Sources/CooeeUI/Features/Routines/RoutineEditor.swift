// One routine while its sheet is open: what is typed, what is wrong with it, and its calls.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class RoutineEditor: Identifiable {
    public enum Doing { case save, delete }
    public enum Key: Equatable { case hidden, asked, shown(String), failed(String) }

    public private(set) var sheet: RoutineSheet
    public var draft: RoutineDraft
    public var on: Bool
    /// Whether it waits for `event` instead of running on a schedule.
    public var waits: Bool
    public var event: Happening?
    public private(set) var doing: Doing?
    public private(set) var key = Key.hidden
    public let bot: String

    private var tried = false
    /// What the server refused, and why: it holds for that draft only.
    private var refused: (draft: RoutineDraft, fault: RoutineFault)?
    @ObservationIgnored private let thread: String?
    @ObservationIgnored private let service: RoutineService
    /// Told after each change; `true` closes the sheet.
    @ObservationIgnored private let changed: (Bool) async -> Void

    init(
        sheet: RoutineSheet, thread: String?, bot: String, service: RoutineService,
        changed: @escaping (Bool) async -> Void
    ) {
        self.sheet = sheet
        self.thread = thread
        self.bot = bot
        self.service = service
        self.changed = changed
        draft = sheet.draft
        on = sheet.on
        waits = sheet.draft.event != nil
        event = sheet.draft.event ?? sheet.offers.first
    }

    public var isNew: Bool { sheet.id.isEmpty }
    public var canSave: Bool { doing == nil && !(waits && event == nil) }

    /// What Save sends: what it waits for counts only when it waits.
    var whole: RoutineDraft {
        var whole = draft
        whole.event = waits ? event : nil
        return whole
    }

    public var events: [Happening] {
        guard let had = sheet.draft.event, !sheet.offers.contains(had) else { return sheet.offers }
        return sheet.offers + [had]
    }

    public var repeats: [Repeat] {
        [.everyDay, .weekly, .everyFewHours, .once] + (sheet.draft.repeat == .custom ? [.custom] : [])
    }

    /// The webhook's address, once the server made it.
    public var address: String? { waits && event == .webhook ? sheet.url : nil }

    /// What is wrong with `field`; `nil` is for what has no field on show.
    public func fault(_ field: RoutineField?) -> String? {
        let draft = whole
        var faults = tried ? routineFaults(draft: draft) : []
        if let refused, refused.draft == draft { faults.append(refused.fault) }
        return faults.first { ($0.field.flatMap { shows($0) ? $0 : nil }) == field }?.why
    }

    private func shows(_ field: RoutineField) -> Bool {
        switch field {
        case .name, .prompt: true
        case .event: waits
        case .repo, .events: waits && event == .github
        case .repeat: !waits
        case .time: !waits && draft.repeat != .custom
        case .days: !waits && draft.repeat == .weekly
        case .date: !waits && draft.repeat == .once
        }
    }

    public func toggle(_ day: Weekday) {
        if let at = draft.days.firstIndex(of: day) { draft.days.remove(at: at) } else { draft.days.append(day) }
    }

    public func save() async {
        guard canSave else { return }
        tried = true
        refused = nil
        let draft = whole
        guard routineFaults(draft: draft).isEmpty else { return }
        doing = .save
        defer { doing = nil }
        do {
            let saved = if isNew, let thread {
                try await service.createRoutine(thread: thread, draft: draft)
            } else {
                try await service.saveRoutine(id: sheet.id, draft: draft, on: on)
            }
            let hasAddress = saved.url != nil && sheet.url == nil
            if hasAddress { take(saved) }
            await changed(!hasAddress)
        } catch {
            refused = (draft, routineRefusal(text: error.localizedDescription))
        }
    }

    /// Stays open on what was saved: a new webhook's address is there to copy.
    private func take(_ saved: RoutineSheet) {
        sheet = saved
        draft = saved.draft
        on = saved.on
        tried = false
        key = .hidden
    }

    public func delete() async {
        guard doing == nil else { return }
        doing = .delete
        defer { doing = nil }
        do {
            try await service.deleteRoutine(id: sheet.id)
            await changed(true)
        } catch {
            refused = (whole, routineRefusal(text: error.localizedDescription))
        }
    }

    public func showKey() async {
        guard key != .asked else { return }
        key = .asked
        do {
            key = .shown(try await service.routineKey(id: sheet.id))
        } catch {
            key = .failed(error.localizedDescription)
        }
    }
}
