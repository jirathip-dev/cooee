import CooeeFFI
import Foundation

// The bot panel's rules sheet.
extension PersonaPanelModel {
    /// Prepares a stable `RulesModel` for the active Rules sheet presentation so parent re-renders
    /// never recreate it mid-session.
    @discardableResult
    public func openRules() -> RulesModel? {
        guard let persona = panel?.persona else { return nil }
        let created = RulesModel(
            personaId: persona.id,
            personaName: persona.name,
            agent: currentAgent,
            service: service
        )
        rulesModel = created
        return created
    }

    /// Clears the active `RulesModel` once the Rules sheet finishes dismissing.
    public func clearRules() {
        rulesModel = nil
    }
}
