/// The pages in Settings, in the order they are listed. Each page is a view in its feature's folder.
public enum SettingsSection: String, CaseIterable, Identifiable, Hashable, Sendable {
    case look
    case notifications
    case signins
    case devices
    case connectors

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .look: "Look"
        case .notifications: "Notifications"
        case .signins: "Sign-ins"
        case .devices: "Devices"
        case .connectors: "Connectors"
        }
    }

    public var symbol: String {
        switch self {
        case .look: "paintbrush"
        case .notifications: "bell"
        case .signins: "person.badge.key"
        case .devices: "laptopcomputer.and.iphone"
        case .connectors: "puzzlepiece.extension"
        }
    }
}
