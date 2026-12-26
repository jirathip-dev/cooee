/// The settings screens' models, one per feature, for the server the app is paired with.
@MainActor
public final class SettingsModel {
    public let signIns: SignInsModel
    public let devices: DevicesModel
    public let connectors: ConnectorsModel

    public init(service: PanelService?) {
        signIns = SignInsModel(service: service)
        devices = DevicesModel(service: service)
        connectors = ConnectorsModel(service: service)
    }

    /// Whether something in Settings waits on the owner.
    public var needsAttention: Bool {
        signIns.needsSignInCount > 0 || connectors.needsSignInCount > 0 || !devices.pairAsks.isEmpty
    }

    public func loadAll() async {
        async let accounts: Void = signIns.load()
        async let paired: Void = devices.load()
        async let connected: Void = connectors.load()
        _ = await (
            accounts,
            paired,
            connected,
        )
    }

    public func stopPolling() {
        signIns.stopPolling()
        connectors.stopPolling()
    }
}
