// Settings › Devices (`docs/design/v2-settings`): pending pairing approvals on top (check word + Decline /
// `Approve · Face ID`), paired devices (`This device` badge, rename, Unpair/Remove confirm), `Pair a device`
// QR + 6-digit code, and Passkeys management (`Register this device`, list, Remove confirm).
import CooeeFFI
import SwiftUI

public struct DevicesView: View {
    @Environment(\.look) private var look
    @Bindable var model: SettingsModel
    var onUnpairSelf: () -> Void = {}

    @State private var renaming: DeviceInfo?
    @State private var renameText = ""
    @State private var removingDevice: DeviceInfo?
    @State private var removingPasskey: PasskeyInfo?

    public init(model: SettingsModel, onUnpairSelf: @escaping () -> Void = {}) {
        self.model = model
        self.onUnpairSelf = onUnpairSelf
    }

    public var body: some View {
        SettingsPage {
            headerRow
            if !model.pairAsks.isEmpty { approvalsSection }
            if let code = model.pairCode { pairCodeCard(code) }
            devicesSection
            passkeysSection
            if let problem = model.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
            }
        }
        .task { await model.loadDevices() }
        .sheet(item: $renaming) { device in renameSheet(device).environment(\.look, look) }
        .confirmationDialog(
            removingDevice?.me == true ? "Unpair this device?" : "Remove \(removingDevice?.label ?? "device")?",
            isPresented: Binding(get: { removingDevice != nil }, set: { if !$0 { removingDevice = nil } }),
            titleVisibility: .visible
        ) {
            Button(removingDevice?.me == true ? "Unpair" : "Remove", role: .destructive) {
                if let dev = removingDevice {
                    removingDevice = nil
                    Task {
                        if await model.removeDevice(dev), dev.me { onUnpairSelf() }
                    }
                }
            }
            Button("Cancel", role: .cancel) { removingDevice = nil }
        } message: {
            Text(removingDevice?.me == true
                ? "This device will lose access until you pair it again."
                : "That device will need a fresh code to reconnect.")
        }
        .confirmationDialog(
            "Remove passkey?",
            isPresented: Binding(get: { removingPasskey != nil }, set: { if !$0 { removingPasskey = nil } }),
            titleVisibility: .visible
        ) {
            Button("Remove", role: .destructive) {
                if let key = removingPasskey {
                    removingPasskey = nil
                    Task { await model.removePasskey(key) }
                }
            }
            Button("Cancel", role: .cancel) { removingPasskey = nil }
        } message: {
            Text("Removing a passkey prevents that device from signing owner approvals.")
        }
    }

    private var headerRow: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text("Devices").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
                Text("Paired phones, tablets, Macs and passkeys.").ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
            Spacer()
            ActionPill(title: "Pair a device", symbol: "qrcode", prominent: true) {
                Task { await model.openPairCode() }
            }
        }
    }

    private var approvalsSection: some View {
        GroupCard("Waiting for approval") {
            ForEach(Array(model.pairAsks.enumerated()), id: \.element.id) { idx, ask in
                if idx > 0 { Hairline() }
                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 8) {
                        Text(ask.label).ui(15, .semibold, look).foregroundStyle(look.palette.foreground)
                        BadgePill(text: ask.word, tone: look.palette.amber)
                        Spacer()
                        Text(Clock.since(ask.at)).ui(12, .regular, look).foregroundStyle(look.palette.mute)
                    }
                    Text("Check that the word \"\(ask.word)\" matches what's shown on \(ask.label).")
                        .ui(13, .regular, look).foregroundStyle(look.palette.mute)
                    HStack(spacing: 10) {
                        ActionPill(title: "Decline", tint: look.palette.red) {
                            Task { await model.declineAsk(ask) }
                        }
                        ActionPill(title: "Approve · Face ID", symbol: "faceid", prominent: true, disabled: model.busy) {
                            Task { await model.approveAsk(ask) }
                        }
                    }
                }
                .padding(14)
            }
        }
    }

    private func pairCodeCard(_ info: PairCodeInfo) -> some View {
        GroupCard("Pair a new device", trailing: "Done", trailingAction: { model.pairCode = nil }) {
            VStack(spacing: 14) {
                QRCodeView(text: info.link, size: 170)
                Text(spacedCode(info.code))
                    .font(.system(size: 28, weight: .bold, design: .monospaced))
                    .foregroundStyle(look.palette.foreground)
                Text(info.host).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
            .frame(maxWidth: .infinity)
            .padding(18)
        }
    }

    private var devicesSection: some View {
        GroupCard("Paired devices") {
            ForEach(Array(model.devices.enumerated()), id: \.element.id) { idx, device in
                if idx > 0 { Hairline() }
                HStack(spacing: 12) {
                    Image(systemName: deviceSymbol(device.by))
                        .font(.system(size: 16))
                        .foregroundStyle(look.palette.lead)
                        .frame(width: 24)
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Text(device.label).ui(15, .semibold, look).foregroundStyle(look.palette.foreground)
                            if device.me { BadgePill(text: "This device", tone: look.palette.lead) }
                        }
                        Text("Last seen \(Clock.since(device.used))")
                            .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                    }
                    Spacer()
                    ActionPill(title: "Rename") {
                        renameText = device.label
                        renaming = device
                    }
                    ActionPill(title: device.me ? "Unpair" : "Remove", tint: look.palette.red) {
                        removingDevice = device
                    }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
            }
        }
    }

    private var passkeysSection: some View {
        GroupCard("Passkeys", trailing: "+ Register", trailingAction: {
            Task { await model.registerThisPasskey() }
        }) {
            if model.passkeys.isEmpty {
                Text("No passkeys registered yet. Register this device to approve sensitive runs and pairings.")
                    .ui(13, .regular, look).foregroundStyle(look.palette.mute).padding(14)
            } else {
                ForEach(Array(model.passkeys.enumerated()), id: \.element.id) { idx, key in
                    if idx > 0 { Hairline() }
                    HStack(spacing: 12) {
                        Image(systemName: "key.fill").font(.system(size: 15)).foregroundStyle(look.palette.green)
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 6) {
                                Text(key.label).ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                                if key.mine { BadgePill(text: "This device", tone: look.palette.green) }
                            }
                            Text("Used \(Clock.since(key.used))")
                                .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                        }
                        Spacer()
                        ActionPill(title: "Remove", tint: look.palette.red) { removingPasskey = key }
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 12)
                }
            }
        }
    }

    private func renameSheet(_ device: DeviceInfo) -> some View {
        VStack(spacing: 16) {
            Text("Rename device").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
            TextField("Device name", text: $renameText)
                .textFieldStyle(.plain)
                .ui(16, .regular, look)
                .padding(12)
                .surface(look, radius: 14, interactive: true)
            HStack(spacing: 10) {
                ActionPill(title: "Cancel") { renaming = nil }
                ActionPill(title: "Save", prominent: true, disabled: renameText.trimmingCharacters(in: .whitespaces).isEmpty) {
                    let next = renameText
                    renaming = nil
                    Task { await model.renameDevice(device, to: next) }
                }
            }
        }
        .padding(24)
        .presentationDetents([.height(210)])
        .background(Backdrop())
    }

    private func spacedCode(_ raw: String) -> String {
        let digits = raw.filter(\.isNumber)
        guard digits.count == 6 else { return raw }
        return "\(digits.prefix(3)) \(digits.suffix(3))"
    }

    private func deviceSymbol(_ by: String) -> String {
        let lower = by.lowercased()
        if lower.contains("iphone") { return "iphone" }
        if lower.contains("ipad") { return "ipad" }
        return "desktopcomputer"
    }
}

extension DeviceInfo: @retroactive Identifiable {}
