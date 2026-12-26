// Settings › Devices (`docs/design`): pending pairing approvals on top (check word + Decline /
// `Approve · Face ID`), pairing another device (QR + 6-digit code) or this one with another Mac, paired devices
// (`This device` badge, rename, Unpair/Remove confirm), and Passkeys management (`Register this device`, list, Remove confirm).
import CooeeFFI
import SwiftUI

public struct DevicesView: View {
    @Environment(\.look) private var look
    @Bindable var model: DevicesModel
    var onUnpairSelf: () -> Void = {}
    var onConnect: () -> Void = {}

    @State private var renaming: DeviceInfo?
    @State private var renameText = ""
    @State private var removingDevice: DeviceInfo?
    @State private var removingPasskey: PasskeyInfo?

    public init(model: DevicesModel, onUnpairSelf: @escaping () -> Void = {}, onConnect: @escaping () -> Void = {}) {
        self.model = model
        self.onConnect = onConnect
        self.onUnpairSelf = onUnpairSelf
    }

    public var body: some View {
        SettingsPage {
            PageTitle("Devices")
            if !model.pairAsks.isEmpty { approvalsSection }
            pairSection
            if model.isPaired {
                devicesSection
                passkeysSection
            }
            connectSection
            if let problem = model.problem ?? model.reading.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
            }
        }
        .task { await model.load() }
        .onDisappear { model.closePairCode() }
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

    private var pairSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            if model.pairCode != nil || model.awaitsCode {
                pairCodeCard
            } else if model.isPaired {
                GroupCard("Pair another device") {
                    Button { Task { await model.openPairCode() } } label: {
                        SettingRow(symbol: "qrcode", title: "Show a code", subtitle: "Scan it with an iPhone or iPad, or type it on a Mac")
                    }
                    .buttonStyle(.plain)
                }
            }
            if let why = model.codeProblem {
                Text(why).ui(13, .regular, look).foregroundStyle(look.palette.red).padding(.horizontal, 4)
            }
        }
    }

    private var connectSection: some View {
        GroupCard("This device") {
            Button(action: onConnect) {
                SettingRow(
                    symbol: "desktopcomputer", title: model.isPaired ? "Connect to another Mac" : "Pair with your Mac",
                    subtitle: "Scan its code or enter its address")
            }
            .buttonStyle(.plain)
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

    /// The code, or a spinner in its place until the server answers.
    private var pairCodeCard: some View {
        GroupCard("Pair a new device", trailing: "Done", trailingAction: model.closePairCode) {
            VStack(spacing: 14) {
                VStack(spacing: 14) {
                    if let info = model.pairCode {
                        QRCodeView(text: info.link, size: 170)
                        Text(spacedCode(info.code))
                            .font(.system(size: 28, weight: .bold, design: .monospaced))
                            .foregroundStyle(look.palette.foreground)
                        Text(info.host).ui(13, .regular, look).foregroundStyle(look.palette.mute)
                    } else {
                        ProgressView()
                    }
                }
                .frame(minHeight: 272)
                ActionPill(title: "New code", disabled: model.awaitsCode) { Task { await model.openPairCode() } }
            }
            .frame(maxWidth: .infinity)
            .padding(18)
        }
    }

    private var devicesSection: some View {
        GroupCard("Paired devices") {
            ForEach(Array(model.rows.enumerated()), id: \.element.id) { idx, device in
                if idx > 0 { Hairline() }
                HStack(spacing: 12) {
                    Image(systemName: deviceSymbol(device.by))
                        .font(.system(size: 16))
                        .foregroundStyle(look.palette.lead)
                        .frame(width: 24)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(device.label).ui(15, .semibold, look).foregroundStyle(look.palette.foreground).lineLimit(2)
                        Text(device.me ? "This device" : "Last seen \(Clock.since(device.used))")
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
                            Text(key.label).ui(15, .medium, look).foregroundStyle(look.palette.foreground).lineLimit(2)
                            Text(key.mine ? "This device · Used \(Clock.since(key.used))" : "Used \(Clock.since(key.used))")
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
