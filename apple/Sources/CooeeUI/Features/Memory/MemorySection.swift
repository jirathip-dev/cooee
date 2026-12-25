import CooeeFFI
import SwiftUI

/// The way to what a bot remembers: one row in its panel.
internal struct MemorySection: View {
    @Environment(\.look) private var look
    let model: MemoryModel
    let name: String
    @State private var open = false

    var body: some View {
        Button { open = true } label: {
            SettingRow(
                symbol: "book.closed", symbolColor: look.palette.foreground, title: "Memory", subtitle: model.count)
        }
        .buttonStyle(.plain)
        .sheet(isPresented: $open) { MemorySheet(model: model, name: name).environment(\.look, look) }
    }
}
