import CooeeFFI

extension ConnectorInfo {
    /// Whether this connector requires an account sign-in (`oauth` or `token`, not `none`).
    public var requiresSignIn: Bool { auth != "none" }

    /// Whether a connected server currently needs sign-in.
    public var needsSignIn: Bool {
        requiresSignIn && (accounts.isEmpty || accounts.contains { $0.state != "signed_in" })
    }

    /// Clean provenance subtitle without dangling separators for typed URL or local command servers.
    public var subtitleLine: String {
        if !publisher.isEmpty && !host.isEmpty { return "\(publisher) · \(host)" }
        if source == "typed" { return host.isEmpty ? "Not reviewed" : "Not reviewed · \(host)" }
        if source == "command" { return "Command on this Mac" }
        return [publisher, host].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}
