// Settings › Connectors: the services the bots can use, each with its accounts or a Sign in button.
import CooeeFFI
import SwiftUI

public struct ConnectorsView: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    let model: ConnectorsModel
    @State private var adding = false
    @State private var opened: Opened?
    @State private var next: String?

    private struct Opened: Identifiable {
        let id: String
    }

    public init(model: ConnectorsModel) {
        self.model = model
    }

    public var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 9) {
                if width != .compact {
                    HStack {
                        Text("Connectors").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
                        Spacer()
                        ConnectorButton(label: "Add") { adding = true }
                    }
                }
                Text("Services your bots can use.").ui(14, .regular, look).foregroundStyle(look.palette.mute)
                if !adding, let why = model.why("") { ConnectorProblem(text: why) }
                if model.data.connectors.isEmpty {
                    Text("No connectors yet.").ui(14, .regular, look).foregroundStyle(look.palette.mute)
                } else {
                    ConnectorCard(items: model.data.connectors, row: row)
                }
            }
            .padding(.horizontal, 17).padding(.top, 12).padding(.bottom, 24)
            .frame(maxWidth: 640, alignment: .leading).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if width == .compact {
                    Button("Add a connector", systemImage: "plus") { adding = true }
                }
            }
        #endif
        .task { await model.load() }
        .onChange(of: model.attachAfterConnect) { _, name in
            if let name, opened == nil { opened = Opened(id: name) }
        }
        .sheet(isPresented: $adding, onDismiss: openNext) {
            AddConnectorSheet(model: model) { next = $0 }.environment(\.look, look)
        }
        .sheet(item: $opened) { ConnectorEntryView(name: $0.id, model: model).environment(\.look, look) }
    }

    private func openNext() {
        if let name = next { opened = Opened(id: name) }
        next = nil
    }

    private func row(_ item: ConnectorInfo) -> some View {
        let line = connectorLine(connector: item)
        return ConnectorRow(
            title: item.label, about: line.about, problem: model.why(item.name), open: { opened = Opened(id: item.name) }
        ) {
            if let account = line.signIn {
                ConnectorSignInButton(model: model, connector: item.name, label: item.label, account: account)
            } else {
                ConnectorChevron()
            }
        }
    }
}
