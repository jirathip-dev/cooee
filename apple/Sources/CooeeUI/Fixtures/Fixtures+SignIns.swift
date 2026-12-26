// Demo sign-ins. ChatGPT shows a code to type in, and the others give one to paste back.
import CooeeFFI
import Foundation

extension FixtureService: SignInService {
    public func signins() async throws -> [SignInRow] { store.with { $0.signins } }
    public func checkLogins() async throws {}

    public func loginStart(provider: String, account: String?, addNew: Bool) async throws {
        store.with { $0.login = (provider, account ?? "account-2") }
    }

    public func loginView(provider: String) async throws -> LoginScreen {
        store.with { s in
            var screen = loginOpening(provider: provider)
            guard s.login?.provider == provider else {
                screen.step = .none
                return screen
            }
            return Fixtures.signInScreen(provider)
        }
    }

    public func loginSend(provider: String, text: String) async throws {
        store.with { s in
            let open = s.login
            s.login = nil
            if let at = s.signins.firstIndex(where: { $0.provider == provider && $0.account == open?.account }) {
                s.signins[at].state = .ready
                s.signins[at].needsSignIn = false
                s.signins[at].about = "Signed in"
                s.signins[at].canSignOut = true
            }
        }
    }

    public func loginCancel(provider: String) async throws { store.with { $0.login = nil } }

    public func loginSignout(provider: String, account: String) async throws {
        store.with { s in
            if let at = s.signins.firstIndex(where: { $0.provider == provider && $0.account == account }) {
                s.signins[at].state = .signedOut
                s.signins[at].needsSignIn = provider == "claude"
                s.signins[at].about = "Signed out"
            }
        }
    }
}

extension Fixtures {
    static func signInScreen(_ provider: String) -> LoginScreen {
        var screen = loginOpening(provider: provider)
        screen.link = "https://auth.example/\(provider)"
        if provider == "codex" {
            screen.step = .enterCode
            screen.code = "KMRT-28VX"
            screen.says =
                "Open the page on this device and enter this code. This card closes by itself when you’re done."
        } else {
            screen.step = .pasteCode
            screen.says = "1. Open the page and sign in.\n2. Copy the code it shows.\n3. Paste it here."
        }
        return screen
    }

    public static func sampleSignIns() -> [SignInRow] {
        [
            SignInRow(
                id: "claude/work", provider: "claude", account: "work", name: "Claude",
                about: "Signed in · work account · 15% of this week used", state: .ready, needsSignIn: false, canSignOut: true,
                signOutSays: "Chief and Planner use this account and can’t work until you sign in again."),
            SignInRow(
                id: "codex/default", provider: "codex", account: "default", name: "ChatGPT",
                about: "Not signed in", state: .signedOut, needsSignIn: false, canSignOut: true, signOutSays: "No bot needs this account."),
            SignInRow(
                id: "gemini/work", provider: "gemini", account: "work", name: "Gemini",
                about: "Signed in · work account", state: .ready, needsSignIn: false, canSignOut: true,
                signOutSays: "No bot needs this account."),
        ]
    }
}
