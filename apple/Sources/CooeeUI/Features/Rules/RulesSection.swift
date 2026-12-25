import CooeeFFI
import SwiftUI

/// The way to a bot's rules: one row in its panel. Open whenever the panel's model holds a `RulesModel`.
internal struct RulesSection: View {
    @Environment(\.look) private var look
    let model: PersonaPanelModel

    var body: some View {
        Button { model.openRules() } label: {
            SettingRow(
                symbol: "shield", symbolColor: look.palette.foreground, title: "Rules", subtitle: "Allow, ask and deny")
        }
        .buttonStyle(.plain)
        .sheet(isPresented: Binding(get: { model.rulesModel != nil }, set: { if !$0 { model.clearRules() } })) {
            if let rules = model.rulesModel {
                RulesView(model: rules).environment(\.look, look)
            }
        }
    }
}
