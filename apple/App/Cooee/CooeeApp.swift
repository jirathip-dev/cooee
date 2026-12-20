// The cooee app for iPhone, iPad and Mac: the thin SwiftUI shell over the Rust core.
//
// Where it talks: `COOEE_SERVER` / `COOEE_TOKEN` in the environment, else the server and token saved in the Keychain.
// `-fixtures` draws the design frames' data with no server; `-look terminal|scene` picks the look; `-chat <id>`
// opens a chat at launch; `-panel`, `-settings <section>`, and `-pair` open Wave 7 screens at launch.
import CooeeFFI
import CooeeUI
import SwiftUI

@main
struct CooeeApp: App {
    @State private var app = Launch.app()
    #if os(macOS)
        @Environment(\.openWindow) private var openWindow
    #endif

    var body: some Scene {
        WindowGroup {
            RootView(
                app: app,
                openTerminalWindow: terminalOpener
            )
            .task { await Launch.open(app) }
        }
        #if os(macOS)
            .defaultSize(width: 1280, height: 800)
        #endif

        #if os(macOS)
            Window("Terminal", id: "terminal") {
                TerminalView(model: app.terminalModel)
                    .environment(\.look, Look(palette: .cooeeDark, mode: app.mode))
            }
            .defaultSize(width: 780, height: 520)
        #endif
    }

    private var terminalOpener: (() -> Void)? {
        #if os(macOS)
            return { openWindow(id: "terminal") }
        #else
            return nil
        #endif
    }
}

@MainActor
enum Launch {
    static let arguments = ProcessInfo.processInfo.arguments

    static func value(_ flag: String) -> String? {
        guard let idx = arguments.firstIndex(of: flag), arguments.indices.contains(idx + 1) else { return nil }
        let next = arguments[idx + 1]
        return next.hasPrefix("-") ? nil : next
    }

    static func app() -> AppModel {
        ServerKeychain.purgeLegacyDefaults()
        return AppModel.launch(
            arguments: arguments,
            environment: ProcessInfo.processInfo.environment,
            credentials: ServerKeychain(),
            device: device
        )
    }

    static var device: String {
        #if os(macOS)
            "Mac"
        #else
            UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone"
        #endif
    }

    static func open(_ app: AppModel) async {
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
