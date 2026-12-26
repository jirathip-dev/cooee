/// The pages in Settings, in the order they are listed. Each page is a view in its feature's folder.
public enum SettingsSection: String, CaseIterable, Identifiable, Hashable, Sendable {
    case signins
    case connectors
    case notifications
    case devices
    case look

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .signins: "Sign-ins"
        case .connectors: "Connectors"
        case .notifications: "Notifications"
        case .devices: "Devices"
        case .look: "Look and sound"
        }
    }

    public var symbol: String {
        switch self {
        case .signins: "key"
        case .connectors: "powerplug.portrait"
        case .notifications: "bell"
        case .devices: "iphone"
        case .look: "asterisk"
        }
    }

    /// How far its symbol turns to stand as it does in the design.
    var turn: Double {
        switch self {
        case .signins: -135
        case .connectors, .notifications, .devices, .look: 0
        }
    }
}
