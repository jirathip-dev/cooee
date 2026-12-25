import CooeeFFI
import Foundation

/// The accounts the agents run on.
public protocol SignInService: AnyObject, Sendable {
    func signins() async throws -> [SignInRow]
    func checkLogins() async throws
    func loginStart(provider: String, account: String?, addNew: Bool) async throws
    func loginView(provider: String) async throws -> LoginScreen
    func loginSend(provider: String, text: String) async throws
    func loginCancel(provider: String) async throws
    func loginSignout(provider: String, account: String) async throws
}

extension CooeeClient: SignInService {}
