// Face ID (or the device passcode) before an answer that needs the owner's proof.
import Foundation
import LocalAuthentication

public enum Owner {
    /// Whether the owner proved it's them; `true` where the device has no way to ask (a Mac without Touch ID still
    /// asks for the login password).
    public static func confirm(_ reason: String) async -> Bool {
        let context = LAContext()
        var error: NSError?
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) else { return true }
        return (try? await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)) ?? false
    }
}
