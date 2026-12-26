import CooeeFFI
import SwiftUI

/// Adds a reviewed connector, or any by its address.
struct AddConnectorSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let model: ConnectorsModel
    var added: (String) -> Void = { _ in }
    @State private var address = ""

    var body: some View {
        ConnectorPage(title: "Add a connector", back: { dismiss() }) {
            if !model.data.catalogue.isEmpty {
                ConnectorCard(items: model.data.catalogue) { item in
                    ConnectorRow(
                        title: item.label, about: connectorFrom(connector: item), problem: model.why(item.name)
                    ) {
                        ConnectorButton(label: "Add", of: item.label) { add(item.name) }.disabled(model.busy)
                    }
                }
            }
            ConnectorCaption(text: "Or type its address")
            ConnectorField(hint: "https://mcp.example.com/mcp", text: $address).disabled(model.busy)
            if let why = model.why("") { ConnectorProblem(text: why).padding(.top, 8) }
            HStack {
                Spacer()
                CardButton(label: "Add", strong: true) { add(address) }
                    .disabled(model.busy || blank).opacity(model.busy || blank ? 0.45 : 1)
            }
            .padding(.top, 14)
        }
        .interactiveDismissDisabled(model.busy)
        .onAppear { model.clearProblem() }
    }

    private var blank: Bool { address.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    private func add(_ target: String) {
        Task {
            guard let name = await model.add(target) else { return }
            dismiss()
            added(name)
        }
    }
}
