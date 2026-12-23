// Settings v2 (`docs/design/v2-settings`): Avatar menu root on iPhone (`NavigationStack`), sidebar + active page on
// Mac/iPad. Sections: Look (+ App Icon picker), Notifications, Sign-ins, Devices, Connectors (with amber
// `N needs sign-in`), and Terminal (opens in-place on iOS or via dedicated macOS window when available).
import CooeeFFI
import SwiftUI

public enum SettingsSection: String, CaseIterable, Identifiable, Hashable, Sendable {
    case look
    case notifications
    case signins
    case devices
    case connectors
    case terminal

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .look: "Look"
        case .notifications: "Notifications"
        case .signins: "Sign-ins"
        case .devices: "Devices"
        case .connectors: "Connectors"
        case .terminal: "Terminal"
        }
    }

    public var symbol: String {
        switch self {
        case .look: "paintbrush"
        case .notifications: "bell"
        case .signins: "person.badge.key"
        case .devices: "laptopcomputer.and.iphone"
        case .connectors: "puzzlepiece.extension"
        case .terminal: "terminal"
        }
    }
}

public struct SettingsView: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.dismiss) private var dismiss
    @AppStorage("cooee.appearance") private var appearance = ""
    @State private var refreshing = false
    @Bindable var app: AppModel
    @Bindable var settings: SettingsModel
    @Bindable var terminal: TerminalModel
    var onOpenTerminalWindow: (() -> Void)?
    var onPairAnother: (() -> Void)?

    @State private var selected: SettingsSection
    @State private var path: [SettingsSection]

    public init(
        app: AppModel,
        settings: SettingsModel,
        terminal: TerminalModel,
        initial: SettingsSection = .look,
        onOpenTerminalWindow: (() -> Void)? = nil,
        onPairAnother: (() -> Void)? = nil
    ) {
        self.app = app
        self.settings = settings
        self.terminal = terminal
        self.onOpenTerminalWindow = onOpenTerminalWindow
        self.onPairAnother = onPairAnother
        _selected = State(initialValue: initial)
        _path = State(initialValue: initial == .look ? [] : [initial])
    }

    public var body: some View {
        Group {
            if width == .compact {
                compactRoot
            } else {
                wideRoot
            }
        }
        .background(Backdrop())
        #if os(macOS)
            .frame(minWidth: 780, minHeight: 560)
        #endif
        .task { await settings.loadAll() }
        .onChange(of: app.settingsSection) { _, next in
            selected = next
            path = next == .look ? [] : [next]
        }
        .onDisappear { settings.stopPolling() }
    }

    private var compactRoot: some View {
        NavigationStack(path: $path) {
            SettingsPage {
                HStack {
                    Text("Settings").ui(24, .bold, look).foregroundStyle(look.palette.foreground)
                    Spacer()
                    ActionPill(title: "Done") { dismiss() }
                }
                menuList { section in
                    path.append(section)
                }
            }
            .navigationDestination(for: SettingsSection.self) { section in
                detailView(section)
                    .navigationTitle(section.title)
            }
        }
    }

    private var wideRoot: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Settings").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
                Spacer()
                ActionPill(title: "Done") { dismiss() }
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
            Hairline(inset: 0)
            HStack(spacing: 0) {
                sidebar.frame(width: 244)
                Rectangle().fill(look.palette.edge).frame(width: 1)
                detailView(selected).frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
    }

    private var sidebar: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(SettingsSection.allCases) { section in
                    sidebarRow(section)
                }
                refreshControl
            }
            .padding(12)
        }
    }

    private func sidebarRow(_ section: SettingsSection) -> some View {
        let active = selected == section
        let badge = sectionBadge(section, compact: true)
        return Button {
            if section == .terminal, let onOpenTerminalWindow {
                onOpenTerminalWindow()
            } else {
                selected = section
            }
        } label: {
            HStack(spacing: 10) {
                Image(systemName: section.symbol)
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(active ? look.palette.lead : look.palette.mute)
                    .frame(width: 20)
                Text(section.title)
                    .ui(14, active ? .semibold : .regular, look)
                    .lineLimit(1)
                    .foregroundStyle(active ? look.palette.foreground : look.palette.mute)
                Spacer(minLength: 4)
                if let badge { BadgePill(text: badge.text, tone: badge.tone) }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 9)
            .background(
                active ? look.palette.lead.opacity(look.palette.dark ? 0.2 : 0.12) : .clear,
                in: RoundedRectangle(cornerRadius: look.radius(10)))
        }
        .buttonStyle(.plain)
    }

    private func menuList(select: @escaping (SettingsSection) -> Void) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            GroupCard("Appearance") {
                menuButton(.look, subtitle: look.palette.dark ? "Dark" : "Light", select: select)
                Hairline()
                menuButton(.notifications, subtitle: app.notificationsEnabled ? "On" : "Off", select: select)
            }
            GroupCard("Your Mac") {
                menuButton(.signins, subtitle: "\(settings.signins.count) accounts", select: select)
                Hairline()
                menuButton(.devices, subtitle: "\(settings.devices.count) paired", select: select)
                Hairline()
                menuButton(.connectors, subtitle: "\(settings.connectors.connectors.count) connected", select: select)
                Hairline()
                menuButton(.terminal, subtitle: "Shells on your Mac", select: select)
            }
            GroupCard {
                refreshControl
                if app.isPaired { Hairline() }
                Button {
                    if let onPairAnother {
                        onPairAnother()
                    } else {
                        dismiss()
                        app.showPairing = true
                    }
                } label: {
                    SettingRow(symbol: "qrcode", title: "Pair another device", subtitle: "Connect to a Mac with QR or code")
                }
                .buttonStyle(.plain)
            }
        }
    }

    private func menuButton(_ section: SettingsSection, subtitle: String, select: @escaping (SettingsSection) -> Void) -> some View {
        Button { select(section) } label: {
            SettingRow(symbol: section.symbol, title: section.title, subtitle: subtitle, badge: sectionBadge(section))
        }
        .buttonStyle(.plain)
    }

    private func sectionBadge(_ section: SettingsSection, compact: Bool = false) -> (text: String, tone: Color)? {
        switch section {
        case .connectors where settings.needsSignInCount > 0:
            let label = compact ? "\(settings.needsSignInCount) sign-in" : "\(settings.needsSignInCount) needs sign-in"
            return (label, look.palette.amber)
        case .devices where settings.pendingApprovalsCount > 0:
            return ("\(settings.pendingApprovalsCount) pending", look.palette.amber)
        default:
            return nil
        }
    }

    @ViewBuilder private func detailView(_ section: SettingsSection) -> some View {
        switch section {
        case .look: lookPage
        case .notifications: notificationsPage
        case .signins: SignInsView(model: settings)
        case .devices: DevicesView(model: settings) { app.unpair(); dismiss() }
        case .connectors: ConnectorsView(model: settings, service: app.panelService)
        case .terminal: TerminalView(model: terminal)
        }
    }

    private var lookPage: some View {
        SettingsPage {
            Text("Look").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
            GroupCard("Theme") {
                ForEach(AppAppearance.allCases, id: \.rawValue) { choice in
                    if choice == .dark { Hairline() }
                    Button { appearance = choice.rawValue } label: {
                        HStack {
                            Label(choice == .dark ? "Dark" : "Light", systemImage: choice == .dark ? "moon" : "sun.max")
                            Spacer()
                            if (choice == .dark) == look.palette.dark { Image(systemName: "checkmark") }
                        }
                        .ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                        .padding(14).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits((choice == .dark) == look.palette.dark ? .isSelected : [])
                }
            }
            GroupCard("App Icon") {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 84), spacing: 10)], spacing: 10) {
                    ForEach(AppIconChoice.allCases) { choice in
                        let active = app.appIcon == choice
                        Button { app.selectAppIcon(choice) } label: {
                            VStack(spacing: 6) {
                                AppIconPreview(choice: choice, size: 54)
                                    .overlay {
                                        RoundedRectangle(cornerRadius: 13, style: .continuous)
                                            .strokeBorder(active ? look.palette.lead : .clear, lineWidth: 2)
                                    }
                                Text(choice.title).ui(12, active ? .semibold : .regular, look)
                                    .foregroundStyle(active ? look.palette.foreground : look.palette.mute)
                            }
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 8)
                            .background(
                                active ? look.palette.lead.opacity(0.16) : .clear,
                                in: RoundedRectangle(cornerRadius: look.radius(12)))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(12)
            }
        }
    }

    private var notificationsPage: some View {
        SettingsPage {
            Text("Notifications").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
            GroupCard("Alerts") {
                Toggle(
                    isOn: Binding(
                        get: { app.notificationsEnabled },
                        set: { enabled in
                            app.notificationsEnabled = enabled
                            Task {
                                if enabled {
                                    await app.onRequestPushRegistration?()
                                } else {
                                    await app.unregisterApns()
                                }
                            }
                        }
                    )
                ) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Allow notifications").ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                        Text("Alert when a persona needs approval or finishes a routine.")
                            .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                    }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
                Hairline()
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Push delivery").ui(14, .medium, look).foregroundStyle(look.palette.foreground)
                        Text(app.pushStatus ?? (app.pushEndpoints.isEmpty ? "Not registered yet" : "\(app.pushEndpoints.count) endpoint active"))
                            .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                    }
                    Spacer()
                    ActionPill(title: "Send test alert") {
                        Task { await app.sendTestPush() }
                    }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
            }
        }
        .task { await app.refreshPushStatus() }
    }

    @ViewBuilder private var refreshControl: some View {
        if app.isPaired {
            Button {
                refreshing = true
                Task {
                    await app.refresh()
                    refreshing = false
                }
            } label: {
                Label(refreshing ? "Refreshing…" : "Refresh chats", systemImage: "arrow.clockwise")
                    .ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                    .padding(14).frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .disabled(refreshing)
            if let problem = app.problem {
                Text(problem).font(.footnote).foregroundStyle(look.palette.red).padding(.horizontal, 14)
            }
        }
    }
}
