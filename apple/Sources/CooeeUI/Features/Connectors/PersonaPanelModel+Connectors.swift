import CooeeFFI
import Foundation

// The bot panel's connector calls.
extension PersonaPanelModel {
    public func setConnectors(_ picks: [ConnectorPick]) async {
        guard let service else { return }
        do {
            let saved = try await service.setPersonaConnectors(personaId: personaId, picks: picks)
            panel?.persona = saved
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
    }
}
