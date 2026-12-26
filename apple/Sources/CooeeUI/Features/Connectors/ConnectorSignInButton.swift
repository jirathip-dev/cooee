// Signs one account of a connector in: in the browser, or with a token pasted into a sheet.
import AuthenticationServices
import CooeeFFI
import SwiftUI

struct ConnectorSignInButton: View {
    @Environment(\.look) private var look
    @Environment(\.webAuthenticationSession) private var browser
    let model: ConnectorsModel
    let connector: String
    let label: String
    let account: String
    @State private var pasting = false

    private var waiting: Bool {
        model.activeSignIn?.name == connector && model.activeSignIn?.account == account
    }

    var body: some View {
        ConnectorButton(label: waiting ? "Cancel" : "Sign in", of: label) {
            if waiting { model.cancelSignIn() } else { Task { await start() } }
        }
        .sheet(isPresented: $pasting, onDismiss: model.cancelSignIn) {
            ConnectorTokenSheet(label: label, connector: connector, model: model).environment(\.look, look)
        }
    }

    private func start() async {
        guard let info = await model.startSignIn(name: connector, account: account) else { return }
        guard let page = info.open.flatMap(URL.init(string:)) else {
            pasting = true
            return
        }
        do {
            _ = try await browser.authenticate(
                using: page, callback: .customScheme(info.until ?? "cooee"),
                preferredBrowserSession: .shared, additionalHeaderFields: [:])
            if model.activeSignIn?.info?.flow == info.flow { await model.completeSignIn(flow: info.flow) }
        } catch {
            guard model.activeSignIn?.info?.flow == info.flow else { return }
            if case ASWebAuthenticationSessionError.canceledLogin = error {
                model.cancelSignIn()
            } else {
                model.failSignIn(error.localizedDescription)
            }
        }
    }
}

struct ConnectorTokenSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let label: String
    let connector: String
    let model: ConnectorsModel
    @State private var token = ""

    var body: some View {
        ConnectorForm(
            title: "Sign in to \(label)", says: model.activeSignIn?.info?.help ?? "",
            problem: model.why(connector), save: "Save", busy: model.busy, ready: !token.isBlank, submit: save
        ) {
            ConnectorField(hint: "Paste the token", text: $token, secret: true)
        }
    }

    private func save() {
        Task { if await model.submitToken(token) { dismiss() } }
    }
}

struct ConnectorClientSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let connector: ConnectorInfo
    let model: ConnectorsModel
    @State private var id = ""
    @State private var secret = ""

    var body: some View {
        ConnectorForm(
            title: "Your own sign-in client",
            says: "Make a client for Cooee at \(connector.label) with this redirect address.",
            problem: model.why(connector.name), save: "Save", busy: model.busy, ready: !id.isBlank, submit: save
        ) {
            if let address = model.service?.connectorCallback() {
                Text(address).ui(14, .regular, look).foregroundStyle(look.palette.foreground)
                    .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            ConnectorField(hint: "Client ID", text: $id)
            ConnectorField(hint: "Client secret, if it has one", text: $secret, secret: true)
        }
    }

    private func save() {
        Task { if await model.saveClient(name: connector.name, id: id, secret: secret) { dismiss() } }
    }
}

/// A short sheet to type in. What was typed stays when saving fails, with the reason under it.
struct ConnectorForm<Fields: View>: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let title: String
    let says: String
    let problem: String?
    let save: String
    let busy: Bool
    let ready: Bool
    let submit: () -> Void
    @ViewBuilder let fields: () -> Fields

    var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 10) {
                Text(title).ui(20, .bold, look).foregroundStyle(look.palette.foreground)
                    .accessibilityAddTraits(.isHeader)
                if !says.isEmpty {
                    Text(says).ui(15, .regular, look).foregroundStyle(look.palette.mute)
                        .fixedSize(horizontal: false, vertical: true)
                }
                fields().disabled(busy)
                if let problem { ConnectorProblem(text: problem) }
                HStack(spacing: 10) {
                    Spacer()
                    CardButton(label: "Cancel") { dismiss() }.disabled(busy)
                    CardButton(label: save, strong: true, action: submit).disabled(busy || !ready)
                        .opacity(busy || !ready ? 0.45 : 1)
                }
                .padding(.top, 8)
            }
            .padding(20)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        .presentationDetents([.medium, .large])
        .interactiveDismissDisabled(busy)
    }
}

struct ConnectorField: View {
    @Environment(\.look) private var look
    let hint: String
    @Binding var text: String
    var secret = false

    var body: some View {
        Group {
            if secret, !look.still {
                SecureField(hint, text: $text).textFieldStyle(.plain).ui(16, .regular, look)
            } else {
                StillField(placeholder: hint, text: $text, fontSize: 16)
            }
        }
        .foregroundStyle(look.palette.foreground)
        .autocorrectionDisabled()
        #if os(iOS)
            .textInputAutocapitalization(.never)
        #endif
        .padding(.horizontal, 13).padding(.vertical, 12)
        .background(look.palette.card, in: .rect(cornerRadius: 12))
    }
}

extension String {
    fileprivate var isBlank: Bool { trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
}
