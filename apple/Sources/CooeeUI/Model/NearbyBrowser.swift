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
        let params = NWParameters()
        params.includePeerToPeer = true
        let nw = NWBrowser(for: .bonjour(type: "_cooee._tcp", domain: nil), using: params)
        nw.stateUpdateHandler = { [weak self] state in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.browsing = state == .ready
            }
        }
        nw.browseResultsChangedHandler = { [weak self] results, _ in
            let parsed = results.compactMap(Self.mac(from:)).sorted { $0.name < $1.name }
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

    private nonisolated static func mac(from result: NWBrowser.Result) -> NearbyMac? {
        guard case .service(let name, _, let domain, _) = result.endpoint else { return nil }
        let host = name.lowercased().replacing(" ", with: "-")
        let cleanDomain = domain.hasSuffix(".") ? String(domain.dropLast()) : domain
        let suffix = cleanDomain.isEmpty ? "local" : cleanDomain
        let url = "https://\(host).\(suffix):4747"
        return NearbyMac(id: "\(name).\(suffix)", name: name, url: url)
    }
}
