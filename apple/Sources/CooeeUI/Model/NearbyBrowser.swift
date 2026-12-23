// Bonjour discovery (`_cooee._tcp`) for Nearby Macs in the Pairing flow.
import Foundation
import Network
import Observation

public struct NearbyMac: Identifiable, Hashable, Sendable {
    public let id: String
    public let name: String
    public let url: String

    public init(id: String, name: String, url: String) {
        self.id = id
        self.name = name
        self.url = url
    }
}

@MainActor @Observable
public final class NearbyBrowser {
    public private(set) var found: [NearbyMac] = []
    public private(set) var browsing = false

    @ObservationIgnored private var browser: NWBrowser?

    public init() {}

    public func start() {
        guard browser == nil else { return }
        let params = NWParameters.tcp
        params.includePeerToPeer = true
        let nw = NWBrowser(for: .bonjourWithTXTRecord(type: "_cooee._tcp", domain: nil), using: params)
        nw.stateUpdateHandler = { [weak self] state in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.browsing = state == .ready
            }
        }
        nw.browseResultsChangedHandler = { [weak self] results, _ in
            let parsed = Self.deduplicated(results.compactMap(Self.mac(from:)))
            Task { @MainActor [weak self] in
                self?.found = parsed
            }
        }
        nw.start(queue: .global(qos: .userInitiated))
        browser = nw
    }

    public func stop() {
        browser?.cancel()
        browser = nil
        browsing = false
    }

    internal nonisolated static func mac(from result: NWBrowser.Result) -> NearbyMac? {
        let serviceName: String? =
            if case .service(let name, _, _, _) = result.endpoint { name } else { nil }
        return mac(from: result.metadata, fallbackName: serviceName)
    }

    internal nonisolated static func mac(
        from metadata: NWBrowser.Result.Metadata,
        fallbackName: String? = nil
    ) -> NearbyMac? {
        guard case .bonjour(let txt) = metadata,
            let rawURL = txt["url"]?.trimmingCharacters(in: .whitespacesAndNewlines),
            let parsed = URL(string: rawURL),
            parsed.scheme?.lowercased() == "https",
            let host = parsed.host(), !host.isEmpty
        else { return nil }
        let txtName = txt["name"]?.trimmingCharacters(in: .whitespacesAndNewlines)
        let serviceName = fallbackName?.trimmingCharacters(in: .whitespacesAndNewlines)
        let displayName =
            (txtName?.isEmpty == false ? txtName : nil)
            ?? (serviceName?.isEmpty == false ? serviceName : nil)
            ?? host
        return NearbyMac(id: rawURL, name: displayName, url: rawURL)
    }

    internal nonisolated static func deduplicated(_ items: [NearbyMac]) -> [NearbyMac] {
        var seen: Set<String> = []
        var unique: [NearbyMac] = []
        for mac in items.sorted(by: { ($0.name, $0.url) < ($1.name, $1.url) }) {
            if seen.insert(mac.url).inserted {
                unique.append(mac)
            }
        }
        return unique
    }
}
