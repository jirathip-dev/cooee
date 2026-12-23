// Launch factories for `AppModel`: fixtures demo mode, env/saved server credentials, and Keychain persistence.
import CooeeFFI
import Foundation

extension AppModel {
    /// Creates the app model backed by `credentials` (Keychain in the app, in-memory in tests),
    /// persisting future pairing/unpairing changes there.
    public static func launch(
        arguments: [String],
        environment: [String: String],
        credentials: CredentialStore,
        device: String
    ) -> AppModel {
        let saved = credentials.load()
        let model = launch(
            arguments: arguments,
            environment: environment,
            savedURL: saved?.url,
            savedToken: saved?.token,
            device: device
        )
        model.onCredentialsChange = { url, token in
            if let url, let token {
                credentials.save(StoredServer(url: url, token: token))
            } else {
                credentials.clear()
            }
        }
        return model
    }

    /// Creates the app model for launch: `-fixtures` uses demo data, a configured server builds a client for
    /// `CooeeClient` (surfacing any setup error instead of silently hiding it), and an unpaired app stays unpaired.
    public static func launch(
        arguments: [String],
        environment: [String: String],
        savedURL: String?,
        savedToken: String?,
        device: String
    ) -> AppModel {
        let mode = flag("-look", in: arguments).flatMap(LookMode.init(rawValue:)) ?? .modern
        if arguments.contains("-fixtures") {
            return AppModel(service: FixtureService(), mode: mode, device: device)
        }
        let envURL = nonEmpty(environment["COOEE_SERVER"])
        let envToken = nonEmpty(environment["COOEE_TOKEN"])
        let saved = nonEmpty(savedURL)
        guard let url = envURL ?? saved else {
            return AppModel(service: nil, mode: mode, device: device)
        }
        // Only attach a saved token when talking to the saved server it belongs to.
        let token = envToken ?? (saved != nil && url == saved ? nonEmpty(savedToken) : nil)
        do {
            let client = try CooeeClient(server: Server(url: url, token: token), device: device, retryMs: 2000)
            return AppModel(service: client, mode: mode, device: device)
        } catch {
            return AppModel(
                service: nil, mode: mode,
                problem: "That server address isn't valid (\(url)): \(error.localizedDescription)", device: device)
        }
    }

    fileprivate static func nonEmpty(_ value: String?) -> String? {
        guard let value, !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        return value
    }
}
