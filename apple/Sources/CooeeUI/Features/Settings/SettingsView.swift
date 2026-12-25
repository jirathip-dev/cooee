// Settings v2 (`docs/design`): Avatar menu root on iPhone (`NavigationStack`), sidebar + active page on
// Mac/iPad. Sections: Look (+ App Icon picker), Notifications, Sign-ins, Devices, and Connectors (with amber
// `N needs sign-in`).
import CooeeFFI
import SwiftUI

public struct SettingsView: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.dismiss) private var dismiss
    @State private var refreshing = false
    @Bindable var app: AppModel
    let settings: SettingsModel
    var onPairAnother: (() -> Void)?

    @State private var selected: SettingsSection
    @State private var path: [SettingsSection]

    public init(
        app: AppModel,
        settings: SettingsModel,
        initial: SettingsSection = .look,
        onPairAnother: (() -> Void)? = nil
    ) {
        self.app = app
        self.settings = settings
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
            selected = section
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
                in: RoundedRectangle(cornerRadius: 10))
        }
        .buttonStyle(.plain)
    }

    private func menuList(select: @escaping (SettingsSection) -> Void) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            GroupCard("Appearance") {
                menuButton(.look, subtitle: look.palette.dark ? "Dark" : "Light", select: select)
                Hairline()
                menuButton(.notifications, subtitle: app.push.enabled ? "On" : "Off", select: select)
            }
            GroupCard("Your Mac") {
                menuButton(.signins, subtitle: "\(settings.signIns.rows.count) accounts", select: select)
                Hairline()
                menuButton(.devices, subtitle: "\(settings.devices.rows.count) paired", select: select)
                Hairline()
                menuButton(.connectors, subtitle: "\(settings.connectors.data.connectors.count) connected", select: select)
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
        case .connectors where settings.connectors.needsSignInCount > 0:
            let label = compact ? "\(settings.connectors.needsSignInCount) sign-in" : "\(settings.connectors.needsSignInCount) needs sign-in"
            return (label, look.palette.amber)
        case .devices where settings.devices.pairAsks.count > 0:
            return ("\(settings.devices.pairAsks.count) pending", look.palette.amber)
        default:
            return nil
        }
    }

    @ViewBuilder private func detailView(_ section: SettingsSection) -> some View {
        switch section {
        case .look: LookPage(icon: app.icon)
        case .notifications: NotificationsPage(push: app.push)
        case .signins: SignInsView(model: settings.signIns)
        case .devices: DevicesView(model: settings.devices) { app.unpair(); dismiss() }
        case .connectors: ConnectorsView(model: settings.connectors, service: app.panelService)
        }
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
