// The cooee app for iPhone and iPad: thin SwiftUI shell over the Rust core (`cooee-core`).
//
// Launch flags: `COOEE_SERVER` / `COOEE_TOKEN` in the environment, else credentials in the shared Keychain.
// `-fixtures` loads sample fixtures with no server; `-chat <id>` opens
// a chat at launch; `-panel`, `-settings <section>`, and `-pair` open those screens at launch.
import CooeeFFI
import CooeeUI
import SwiftUI
import UIKit

@main
internal struct CooeeApp: App {
    @UIApplicationDelegateAdaptor(PushDelegate.self) private var delegate

    @State private var app = Launch.app()

    internal init() {
        CooeeShortcuts.updateAppShortcutParameters()
    }

    internal var body: some Scene {
        WindowGroup {
            RootView(app: app)
                .task { await startApp() }
        }
    }

    @MainActor private func startApp() async {
        app.notificationsEnabled = !PushDelegate.notificationsDisabled
        app.onAppIconChange = { AppIconLive.apply($0) }
        app.onRequestPushRegistration = { await PushDelegate.requestAuthorization() }
        app.onNotificationsEnabledChange = { PushDelegate.notificationsDisabled = !$0 }
        AppIconLive.apply(app.appIcon)
        PushDelegate.attach(app: app)
        await Launch.open(app)
    }
}

@MainActor
internal enum Launch {
    internal static let arguments = ProcessInfo.processInfo.arguments

    internal static func value(_ flag: String) -> String? {
        guard let idx = arguments.firstIndex(of: flag), arguments.indices.contains(idx + 1) else { return nil }
        let next = arguments[idx + 1]
        return next.hasPrefix("-") ? nil : next
    }

    internal static func app() -> AppModel {
        ServerKeychain.purgeLegacyDefaults()
        let app = AppModel.launch(
            arguments: arguments,
            environment: ProcessInfo.processInfo.environment,
            credentials: ServerKeychain(),
            device: device
        )
        app.glanceFolder = GlanceCache.sharedFolder
        return app
    }

    internal static var device: String {
        UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone"
    }

    internal static func open(_ app: AppModel) async {
        if let id = value("-chat") {
            await app.refresh()
            try? await Task.sleep(for: .milliseconds(300))
            if let row = app.sessions.rows.first(where: { $0.id == id }) { app.open(row) }
        }
        if arguments.contains("-panel"), app.chat != nil {
            try? await Task.sleep(for: .milliseconds(150))
            app.showPanel = true
        }
        if let sectionName = value("-settings"), let section = SettingsSection(rawValue: sectionName) {
            app.openSettings(section)
        } else if arguments.contains("-settings") {
            app.openSettings()
        } else if arguments.contains("-pair") {
            app.showPairing = true
        }
    }
}
