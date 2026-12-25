import SwiftUI

/// Settings › Notifications: alerts on or off, and whether they reach this device.
internal struct NotificationsPage: View {
    @Environment(\.look) private var look
    let push: PushModel

    var body: some View {
        SettingsPage {
            Text("Notifications").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
            GroupCard("Alerts") {
                Toggle(
                    isOn: Binding(
                        get: { push.enabled },
                        set: { enabled in
                            push.enabled = enabled
                            Task {
                                if enabled {
                                    await push.onRequest?()
                                } else {
                                    await push.unregister()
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
                        Text(push.status ?? (push.endpoints.isEmpty ? "Not registered yet" : "\(push.endpoints.count) endpoint active"))
                            .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                    }
                    Spacer()
                    ActionPill(title: "Send test alert") {
                        Task { await push.sendTest() }
                    }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
            }
        }
        .task { await push.refresh() }
    }
}
