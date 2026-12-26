import CooeeFFI
import Foundation

/// Connectors, their accounts, and which a bot may use.
public protocol ConnectorService: ChatService {
    func connectors() async throws -> ConnectorsData
    func addConnector(catalogue: String) async throws -> String
    func addConnectorUrl(url: String, name: String?) async throws -> String
    func removeConnector(name: String) async throws
    func connectorSignin(name: String, account: String) async throws -> ConnectorSignInInfo
    func connectorCallback() -> String
    func connectorToken(name: String, flow: String, value: String) async throws
    func connectorClient(name: String, id: String, secret: String?) async throws
    func connectorFlow(flow: String) async throws -> ConnectorFlowInfo
    func connectorSignout(name: String, account: String) async throws
    func setPersonaConnectors(personaId: String, picks: [ConnectorPick]) async throws -> PersonaDetail
}

extension CooeeClient: ConnectorService {}
