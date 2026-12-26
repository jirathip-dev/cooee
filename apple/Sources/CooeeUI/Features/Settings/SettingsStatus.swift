/// The few words on a page's row in Settings.
struct SettingsStatus: Equatable {
    let words: String
    /// Whether the page waits on the owner.
    var waits = false

    static func signIns(_ count: Int) -> SettingsStatus {
        SettingsStatus(words: count == 1 ? "1 needs sign-in" : "\(count) need sign-in", waits: true)
    }

    /// A page about the server, before there is one.
    static let notPaired = SettingsStatus(words: "Not paired")

    /// A page the server never answered for: nothing while it is asked, and that it failed once it has.
    static func unread(_ problem: String?) -> SettingsStatus? {
        problem == nil ? nil : SettingsStatus(words: "Couldn’t load")
    }
}

extension SettingsModel {
    /// What `page`'s row says, or nothing until the server first answers.
    func status(of page: SettingsSection, push: PushModel, look: AppAppearance) -> SettingsStatus? {
        if !devices.isPaired, [.signins, .connectors, .devices].contains(page) { return .notPaired }
        switch page {
        case .signins:
            if signIns.needsSignInCount > 0 { return .signIns(signIns.needsSignInCount) }
            guard signIns.reading.loaded else { return .unread(signIns.reading.problem) }
            return SettingsStatus(words: signIns.signedInCount == 0 ? "Not signed in" : "\(signIns.signedInCount) signed in")
        case .connectors:
            if connectors.needsSignInCount > 0 { return .signIns(connectors.needsSignInCount) }
            guard connectors.store.reading.loaded else { return .unread(connectors.store.reading.problem) }
            let connected = connectors.data.connectors.count
            return SettingsStatus(words: connected == 0 ? "None connected" : "\(connected) connected")
        case .notifications:
            if push.turnedOff { return SettingsStatus(words: "Off") }
            guard push.service != nil else { return .notPaired }
            guard push.reading.loaded else { return .unread(push.reading.problem) }
            return SettingsStatus(words: push.endpoints.isEmpty ? "Off" : "On")
        case .devices:
            if !devices.pairAsks.isEmpty { return SettingsStatus(words: "\(devices.pairAsks.count) waiting", waits: true) }
            guard devices.reading.loaded else { return .unread(devices.reading.problem) }
            return SettingsStatus(words: devices.rows.isEmpty ? "None paired" : "\(devices.rows.count) paired")
        case .look:
            return SettingsStatus(words: look.title)
        }
    }
}
