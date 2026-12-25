import CooeeFFI
import SwiftUI

/// Opens what a bot remembers, from the panel's bottom bar.
internal struct MemoryButton: View {
    @Environment(\.look) private var look
    let model: PersonaPanelModel
    @State private var open = false

    var body: some View {
        ActionPill(title: "Memory · \(model.panel?.notes.count ?? 0)", symbol: "brain") { open = true }
            .sheet(isPresented: $open) { MemorySheet(model: model).environment(\.look, look) }
    }
}
