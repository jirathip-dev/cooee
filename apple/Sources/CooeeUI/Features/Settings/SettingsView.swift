// Settings (`docs/design`): one short list. A row opens its page on iPhone; on iPad the page is next to the list.
import CooeeFFI
import SwiftUI

public struct SettingsView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var app: AppModel
    let settings: SettingsModel
    /// Whether the page goes next to the list. The window says so: a sheet on iPad always calls itself narrow.
    let wide: Bool
    /// Closes Settings and opens the screen that connects this device to another Mac.
    let onConnect: () -> Void
    /// The open page; none is the list alone.
    @State private var page: SettingsSection?

    public init(
        app: AppModel, settings: SettingsModel, wide: Bool, initial: SettingsSection? = nil,
        onConnect: @escaping () -> Void = {}
    ) {
        self.app = app
        self.settings = settings
        self.wide = wide
        self.onConnect = onConnect
        _page = State(initialValue: initial)
    }

    public var body: some View {
        Group {
            if wide { wideRoot } else { compactRoot }
        }
        .environment(\.horizontalSizeClass, wide ? .regular : .compact)
        .background(Backdrop())
        .task { await app.loadSettings() }
        .onChange(of: app.settingsSection) { _, next in page = next }
        .onDisappear { settings.stopPolling() }
    }

    private var compactRoot: some View {
        NavigationStack(path: Binding(get: { page.map { [$0] } ?? [] }, set: { page = $0.last })) {
            StillScroll {
                SettingsList(settings: settings, push: app.push) { page = $0 }
                    .padding(.horizontal, 16).padding(.vertical, 18)
            }
            .background(Backdrop())
            .navigationTitle("Settings")
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Back", systemImage: "chevron.backward") { dismiss() }.labelStyle(.iconOnly)
                }
            }
            .navigationDestination(for: SettingsSection.self) { section in
                detailView(section)
                    .navigationTitle(section.title)
                    .toolbarTitleDisplayMode(.inline)
            }
        }
    }

    private var wideRoot: some View {
        let shown = page ?? .signins
        return VStack(spacing: 0) {
            HStack {
                Text("Settings").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
                Spacer()
                ActionPill(title: "Done") { dismiss() }
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
            Hairline(inset: 0)
            HStack(spacing: 0) {
                StillScroll {
                    SettingsList(settings: settings, push: app.push, beside: shown) { page = $0 }.padding(10)
                }
                .frame(width: 284)
                Rectangle().fill(look.palette.edge).frame(width: 1)
                detailView(shown).frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
    }

    @ViewBuilder private func detailView(_ section: SettingsSection) -> some View {
        switch section {
        case .signins: SignInsView(model: settings.signIns)
        case .connectors: ConnectorsView(model: settings.connectors)
        case .notifications: NotificationsPage(push: app.push)
        case .devices: DevicesView(model: settings.devices, onUnpairSelf: { app.unpair(); dismiss() }, onConnect: onConnect)
        case .look: LookPage(icon: app.icon)
        }
    }
}
