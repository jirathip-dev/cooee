// Demo sign-ins.
import CooeeFFI
import Foundation

extension FixtureService: SignInService {
    public func signins() async throws -> [SignInRow] { store.with { $0.signins } }
    public func checkLogins() async throws {}

    public func loginStart(provider: String, account: String?, addNew: Bool) async throws {
        store.with {
            $0.loginOutput[provider] = "Opening \(provider) sign-in…\nVisit https://auth.example/\(provider)/code and paste the code below."
        }
    }

    public func loginView(provider: String) async throws -> LoginScreen {
        store.with { s in
            LoginScreen(
                state: "running", screen: s.loginOutput[provider] ?? "Waiting for \(provider)…",
                links: ["https://auth.example/\(provider)/code"], why: nil)
        }
    }

    public func loginSend(provider: String, text: String) async throws {
        store.with { s in
            s.loginOutput[provider] = "Signed in."
            if let idx = s.signins.firstIndex(where: { $0.provider == provider }) {
                s.signins[idx].state = .ready
                s.signins[idx].who = "alex@studio.example"
            }
        }
    }

    public func loginCancel(provider: String) async throws { store.with { $0.loginOutput.removeValue(forKey: provider) } }

    public func loginSignout(provider: String, account: String) async throws {
        store.with { s in
            if let idx = s.signins.firstIndex(where: { $0.provider == provider && $0.account == account }) {
                s.signins[idx].state = .signedOut; s.signins[idx].who = nil; s.signins[idx].windows = []
            }
        }
    }
}

extension Fixtures {
    public static func sampleSignIns() -> [SignInRow] {
        let soon = UInt64(Date.now.addingTimeInterval(2 * 3600 + 18 * 60).timeIntervalSince1970 * 1000)
        let week = UInt64(Date.now.addingTimeInterval(3 * 86400).timeIntervalSince1970 * 1000)
        return [
            SignInRow(
                id: "claude-work", provider: "claude", account: "work", title: "Claude",
                who: "alex@studio.example", folder: "~/.claude-work", state: .ready, resetsAt: nil, hot: nil,
                windows: [
                    UsageWindow(id: "5-hour window", usedPct: 38, resetsAt: soon),
                    UsageWindow(id: "7-day window", usedPct: 62, resetsAt: week),
                ],
                readAt: ago(2)),
            SignInRow(
                id: "codex-personal", provider: "codex", account: "personal", title: "Codex",
                who: "alex@personal.example", folder: "~/.codex", state: .limited, resetsAt: soon, hot: "5h",
                windows: [UsageWindow(id: "5-hour limit", usedPct: 100, resetsAt: soon)],
                readAt: ago(1)),
            SignInRow(
                id: "gemini-default", provider: "gemini", account: "default", title: "Gemini",
                who: nil, folder: nil, state: .signedOut, resetsAt: nil, hot: nil, windows: [], readAt: nil),
        ]
    }
}
