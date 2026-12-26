// One bot while its sheet is open: what is typed and picked, why a call failed, and its calls.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class BotEditor: Identifiable {
    public enum Doing { case save, remove }

    public let sheet: BotSheet
    public var draft: BotDraft
    public private(set) var doing: Doing?
    public private(set) var problem: String?
    @ObservationIgnored private let service: BotService
    @ObservationIgnored private let saved: (PersonaDetail) async -> Void
    @ObservationIgnored private let removed: () async -> Void

    init(
        sheet: BotSheet, service: BotService,
        saved: @escaping (PersonaDetail) async -> Void,
        removed: @escaping () async -> Void = {}
    ) {
        self.sheet = sheet
        self.service = service
        self.saved = saved
        self.removed = removed
        draft = sheet.draft
    }

    public var isNew: Bool { sheet.draft.id.isEmpty }
    /// Whether closing the sheet would lose something.
    public var changed: Bool { draft != sheet.draft }
    public var canSave: Bool { doing == nil && botReady(draft: draft) }
    public var birds: BirdChoices { birdChoices(id: draft.id, avatar: draft.avatar) }
    public var model: String { modelLabel(draft: draft, plans: sheet.plans) }
    public var efforts: [String] { effortChoices(draft: draft, plans: sheet.plans) }

    public func has(_ model: String, on plan: ModelPlan) -> Bool {
        hasModel(draft: draft, plan: plan, model: model)
    }

    public func pick(_ model: String, on plan: ModelPlan) {
        draft = pickModel(draft: draft, plan: plan, model: model)
    }

    /// Whether it was saved; else `problem` says why, and the draft stays.
    @discardableResult
    public func save() async -> Bool {
        guard canSave else { return false }
        return await run(.save) {
            let bot = try await self.service.saveBot(was: self.sheet.draft, now: self.draft)
            return { await self.saved(bot) }
        }
    }

    @discardableResult
    public func remove() async -> Bool {
        guard doing == nil, sheet.removal != nil else { return false }
        return await run(.remove) {
            try await self.service.deletePersona(id: self.sheet.draft.id)
            return self.removed
        }
    }

    private func run(_ what: Doing, _ call: () async throws -> () async -> Void) async -> Bool {
        doing = what
        problem = nil
        defer { doing = nil }
        do {
            let then = try await call()
            await then()
            return true
        } catch {
            problem = error.localizedDescription
            return false
        }
    }
}
