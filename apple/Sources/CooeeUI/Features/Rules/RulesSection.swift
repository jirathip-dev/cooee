import CooeeFFI
import SwiftUI

/// The way to a bot's rules, in its panel. Open whenever the panel's model holds a `RulesModel`.
internal struct RulesSection: View {
    @Environment(\.look) private var look
    let model: PersonaPanelModel
    let persona: PersonaDetail

    var body: some View {
        GroupCard {
            Button { model.openRules() } label: {
                SettingRow(symbol: "checkmark.shield", title: "\(persona.name)'s rules", subtitle: "Allow, ask & deny")
            }
            .buttonStyle(.plain)
        }
        .sheet(isPresented: Binding(get: { model.rulesModel != nil }, set: { if !$0 { model.clearRules() } })) {
            if let rules = model.rulesModel {
                RulesView(model: rules).environment(\.look, look)
            }
        }
    }
}
