import CooeeFFI
import SwiftUI

/// Opens what a bot remembers, from the panel's bottom bar.
internal struct MemoryButton: View {
    @Environment(\.look) private var look
    let model: MemoryModel
    let name: String
    @State private var open = false

    var body: some View {
        ActionPill(title: "Memory · \(model.notes.count)", symbol: "brain") { open = true }
            .sheet(isPresented: $open) { MemorySheet(model: model, name: name).environment(\.look, look) }
    }
}
