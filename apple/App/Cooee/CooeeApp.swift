// The cooee app for iPhone, iPad and Mac: the thin SwiftUI shell over the Rust core.
//
// Where it talks: `COOEE_SERVER` / `COOEE_TOKEN` in the environment, else the `server` and `token` it saved.
// `-fixtures` draws the design frames' data with no server; `-look terminal|scene` picks the look; `-chat <id>`
// opens a chat at launch (screenshots).
import CooeeFFI
import CooeeUI
import SwiftUI

@main
struct CooeeApp: App {
    @State private var app = Launch.app()

    var body: some Scene {
        WindowGroup {
            RootView(app: app)
                .task { await Launch.open(app) }
        }
        #if os(macOS)
            .defaultSize(width: 1280, height: 800)
        #endif
    }
}

@MainActor
enum Launch {
    static let arguments = ProcessInfo.processInfo.arguments

    static func value(_ flag: String) -> String? {
        arguments.firstIndex(of: flag).flatMap { arguments.indices.contains($0 + 1) ? arguments[$0 + 1] : nil }
    }

    static func app() -> AppModel {
        let saved = UserDefaults.standard
        return AppModel.launch(
            arguments: arguments,
            environment: ProcessInfo.processInfo.environment,
            savedURL: saved.string(forKey: "server"),
            savedToken: saved.string(forKey: "token"),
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
        guard let id = value("-chat") else { return }
        await app.refresh()
        // A push set before the iPhone's navigation stack is on screen is dropped; let it appear first.
        try? await Task.sleep(for: .milliseconds(300))
        if let row = app.sessions.rows.first(where: { $0.id == id }) { app.open(row) }
    }
}
