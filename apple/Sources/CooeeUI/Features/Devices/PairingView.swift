// Pairing view (`docs/design`): three ways in — Scan QR, Nearby Macs (`_cooee._tcp`), and Enter
// address (6-digit code OR request approval with check word waiting screen).
import CooeeFFI
import SwiftUI

public struct PairingView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var model: PairingModel

    @State private var showScanner = false

    public init(model: PairingModel) {
        self.model = model
    }

    public var body: some View {
        VStack(spacing: 0) {
            header
            Hairline(inset: 0)
            SettingsPage(maxWidth: 500) {
                switch model.step {
                case .choose: chooseStep
                case .code(let url, _): codeStep(url: url)
                case .waiting(let url, let word, _): waitingStep(url: url, word: word)
                case .paired(let url, _): pairedStep(url: url)
                }
                if let problem = model.problem {
                    Text(problem).ui(13, .medium, look).foregroundStyle(look.palette.red)
                }
            }
        }
        .background(Backdrop())
        .sensoryFeedback(trigger: model.step) { _, step in if case .paired = step { .success } else { nil } }
        .sensoryFeedback(trigger: model.problem) { _, problem in problem == nil ? nil : .error }
        .onAppear { model.nearby.start() }
        .onDisappear { model.stop() }
        .sheet(isPresented: $showScanner) {
            QRScannerView { scanned in
                Task { await model.handleScanned(scanned) }
            }
            .environment(\.look, look)
        }
    }

    private var header: some View {
        HStack {
            Text("Pair with your Mac").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
            Spacer()
            ActionPill(title: "Close") {
                model.stop()
                dismiss()
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
    }

    @ViewBuilder private var chooseStep: some View {
        GroupCard("Scan QR code") {
            Button { showScanner = true } label: {
                SettingRow(
                    symbol: "qrcode.viewfinder",
                    title: "Scan pairing QR",
                    subtitle: "Run `cooee pair` or open Settings › Devices on your Mac.")
            }
            .buttonStyle(.plain)
        }

        GroupCard("Nearby Macs") {
            if model.nearby.found.isEmpty {
                HStack(spacing: 10) {
                    if look.still {
                        Image(systemName: "antenna.radiowaves.left.and.right")
                            .foregroundStyle(look.palette.lead)
                    } else {
                        ProgressView().controlSize(.small)
                    }
                    Text("Looking for cooee on your local network…")
                        .ui(14, .regular, look).foregroundStyle(look.palette.mute)
                }
                .padding(14)
            } else {
                ForEach(Array(model.nearby.found.enumerated()), id: \.element.id) { idx, mac in
                    if idx > 0 { Hairline() }
                    Button { model.selectAddress(mac.url) } label: {
                        SettingRow(symbol: "desktopcomputer", title: mac.name, subtitle: mac.url)
                    }
                    .buttonStyle(.plain)
                }
            }
        }

        GroupCard("Enter address or link") {
            VStack(alignment: .leading, spacing: 10) {
                StillField(placeholder: "mac.local:4747 or pairing link", text: $model.address, onSubmit: continueAddress)
                HStack {
                    Spacer()
                    ActionPill(
                        title: "Continue",
                        prominent: true,
                        disabled: model.address.trimmingCharacters(in: .whitespaces).isEmpty
                    ) { continueAddress() }
                }
            }
            .padding(14)
        }
    }

    private func codeStep(url: String) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            GroupCard("Mac") {
                HStack {
                    Text(url).ui(14, .medium, look).foregroundStyle(look.palette.foreground)
                    Spacer()
                    ActionPill(title: "Change") { model.step = .choose }
                }
                .padding(14)
            }

            GroupCard("Enter 6-digit code") {
                VStack(alignment: .leading, spacing: 12) {
                    TextField("730 518", text: $model.code)
                        .textFieldStyle(.plain)
                        .font(.system(size: 24, weight: .bold, design: .monospaced))
                        .foregroundStyle(look.palette.foreground)
                        .onSubmit { Task { await model.submitCode() } }
                    HStack {
                        Spacer()
                        ActionPill(title: model.busy ? "Pairing…" : "Pair", prominent: true, disabled: model.busy) {
                            Task { await model.submitCode() }
                        }
                    }
                }
                .padding(14)
            }

            GroupCard("Or approve on a paired device") {
                VStack(alignment: .leading, spacing: 10) {
                    Text("No code handy? Ask another paired iPhone, iPad or Mac to approve this device with Face ID.")
                        .ui(13, .regular, look).foregroundStyle(look.palette.mute)
                    ActionPill(title: "Ask a paired device", symbol: "faceid", disabled: model.busy) {
                        Task { await model.requestApproval(url: url) }
                    }
                }
                .padding(14)
            }
        }
    }

    private func waitingStep(url: String, word: String) -> some View {
        GroupCard("Waiting for approval") {
            VStack(spacing: 16) {
                ProgressView()
                Text("Check word").ui(13, .medium, look).foregroundStyle(look.palette.mute)
                Text(word)
                    .font(.system(size: 32, weight: .bold, design: .monospaced))
                    .foregroundStyle(look.palette.amber)
                Text("Open Settings › Devices on a paired device connected to \(url) and approve \"\(word)\" with Face ID.")
                    .ui(13, .regular, look)
                    .foregroundStyle(look.palette.mute)
                    .multilineTextAlignment(.center)
                ActionPill(title: "Cancel", tint: look.palette.red) {
                    Task { await model.cancelWaiting() }
                }
            }
            .frame(maxWidth: .infinity)
            .padding(20)
        }
    }

    private func pairedStep(url: String) -> some View {
        GroupCard("Paired") {
            VStack(spacing: 14) {
                Image(systemName: "checkmark.circle.fill")
                    .font(.system(size: 40))
                    .foregroundStyle(look.palette.green)
                Text("Connected to \(url)").ui(16, .semibold, look).foregroundStyle(look.palette.foreground)
                ActionPill(title: "Done", prominent: true) { dismiss() }
            }
            .frame(maxWidth: .infinity)
            .padding(20)
        }
    }

    private func continueAddress() {
        let raw = model.address
        if raw.contains("code=") {
            Task { await model.handleScanned(raw) }
        } else {
            model.selectAddress(raw)
        }
    }
}
