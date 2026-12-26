// Demo connectors.
import CooeeFFI
import Foundation

typealias FlowAnswer = Result<ConnectorFlowInfo, FfiError>

extension FixtureService: ConnectorService {
    /// Fails as a server that says no, while the demo is set to.
    private func allowed() throws {
        if let why = store.with({ $0.connectorRefusal }) { throw FfiError.Http(status: 400, text: why) }
    }

    public func setPersonaConnectors(personaId: String, picks: [ConnectorPick]) async throws -> PersonaDetail {
        try allowed()
        return try store.with { s in
            let known = s.connectors.connectors.map(\.name)
            if let gone = picks.first(where: { !known.contains($0.server) }) {
                throw FfiError.Http(status: 400, text: "there is no connector \(gone.server)")
            }
            if let idx = s.personas.firstIndex(where: { $0.id == personaId }) {
                s.personas[idx].mcp = picks
                return s.personas[idx]
            }
            return s.personas[0]
        }
    }

    public func connectors() async throws -> ConnectorsData {
        let (read, onTheirWay) = store.with { ($0.connectors, $0.connectorsOnTheirWay) }
        try await onTheirWay?()
        return read
    }

    public func addConnector(catalogue: String) async throws -> String {
        try store.with { s in
            if let idx = s.connectors.catalogue.firstIndex(where: { $0.name == catalogue }) {
                s.connectors.connectors.append(s.connectors.catalogue.remove(at: idx))
            } else if !s.connectors.connectors.contains(where: { $0.name == catalogue && $0.reviewed }) {
                throw FfiError.Http(status: 400, text: "the catalogue has no \(catalogue)")
            }
            return catalogue
        }
    }

    public func addConnectorUrl(url: String, name: String?) async throws -> String {
        let item = try Fixtures.customURLConnector(url: url, name: name)
        store.with { s in
            if !s.connectors.connectors.contains(where: { $0.name == item.name }) {
                s.connectors.connectors.append(item)
            }
        }
        return item.name
    }

    public func connectorCallback() -> String { "https://mini.example.ts.net/connectors/callback" }

    public func removeConnector(name: String) async throws {
        store.with { s in
            for at in s.personas.indices { s.personas[at].mcp.removeAll { $0.server == name } }
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == name }) {
                var item = s.connectors.connectors.remove(at: idx)
                item.accounts = []
                if item.reviewed { s.connectors.catalogue.append(item) }
            }
        }
    }

    public func connectorSignin(name: String, account: String) async throws -> ConnectorSignInInfo {
        let connector = store.with { s in s.connectors.connectors.first { $0.name == name } }
        if connector?.auth == "none" {
            throw FfiError.Http(status: 400, text: "\(name) needs no sign-in")
        }
        let token = connector?.auth == "token"
        store.with { $0.connectorSignIn = account }
        return ConnectorSignInInfo(
            flow: "flow-\(name)", help: token ? "Make a token in \(connector?.label ?? name)’s settings." : nil,
            open: token ? nil : "https://auth.example/\(name)", until: token ? nil : "cooee")
    }

    public func connectorToken(name: String, flow: String, value: String) async throws {
        try allowed()
        signIn(name)
    }

    public func connectorClient(name: String, id: String, secret: String?) async throws { try allowed() }

    public func connectorFlow(flow: String) async throws -> ConnectorFlowInfo {
        let scripted = store.with { s in
            s.flowsAsked += 1
            return s.flowAnswers.isEmpty ? nil : s.flowAnswers.removeFirst()
        }
        if let scripted { return try scripted.get() }
        let connector = flow.replacing("flow-", with: "")
        return ConnectorFlowInfo(state: "signed_in", connector: connector, account: signIn(connector), why: nil)
    }

    @discardableResult
    private func signIn(_ name: String) -> String {
        store.with { s in
            let account = s.connectorSignIn ?? "default"
            guard let at = s.connectors.connectors.firstIndex(where: { $0.name == name }) else { return account }
            s.connectors.connectors[at].accounts.removeAll { $0.name == account }
            s.connectors.connectors[at].accounts.append(
                ConnectorAccountInfo(
                    name: account, state: "signed_in", why: nil, scopes: ["read"], since: Fixtures.ago(0), personas: []))
            return account
        }
    }

    public func connectorSignout(name: String, account: String) async throws {
        store.with { s in
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == name }) {
                s.connectors.connectors[idx].accounts.removeAll { $0.name == account }
            }
        }
    }
}

extension Fixtures {
    public static func sampleConnectors() -> ConnectorsData {
        ConnectorsData(
            catalogue: [
                ConnectorInfo(
                    name: "notion", label: "Notion", publisher: "Notion Labs", source: "catalogue",
                    reviewed: true, host: "mcp.notion.com",
                    leaves: "Search queries and pages you ask a persona to read or edit.",
                    checked: "2026-04-01", auth: "oauth", enabled: true, accounts: [],
                    tools: ConnectorToolsInfo(
                        read: ["search_pages", "read_page", "list_databases"],
                        write: ["create_page", "update_page"],
                        never: ["delete_workspace"])),
                ConnectorInfo(
                    name: "calendar", label: "Google Calendar", publisher: "Google", source: "catalogue",
                    reviewed: true, host: "mcp.calendar.google.com",
                    leaves: "Event titles, times and attendees for dates you check.",
                    checked: "2026-04-01", auth: "oauth", enabled: true, accounts: [],
                    tools: ConnectorToolsInfo(
                        read: ["list_events", "free_busy"],
                        write: ["create_event", "update_event"],
                        never: ["delete_calendar"])),
            ],
            connectors: [
                ConnectorInfo(
                    name: "linear", label: "Linear", publisher: "Linear", source: "catalogue",
                    reviewed: true, host: "mcp.linear.app",
                    leaves: "Issue titles, comments and project status queried by attached personas.",
                    checked: "2026-04-01", auth: "oauth", enabled: true,
                    accounts: [
                        ConnectorAccountInfo(
                            name: "work", state: "signed_in", why: nil, scopes: ["read", "issues:write"],
                            since: ago(10080), personas: ["Chief", "Analyst"]),
                    ],
                    tools: ConnectorToolsInfo(
                        read: ["list_issues", "get_issue", "list_projects"],
                        write: ["create_issue", "add_comment"],
                        never: ["delete_team"])),
                ConnectorInfo(
                    name: "github", label: "GitHub", publisher: "GitHub", source: "catalogue",
                    reviewed: true, host: "api.githubcopilot.com",
                    leaves: "Repository names, pull requests and diffs you ask about.",
                    checked: "2026-04-01", auth: "token", enabled: true,
                    accounts: [
                        ConnectorAccountInfo(
                            name: "personal", state: "needs_sign_in", why: "Token expired",
                            scopes: ["repo:read"], since: ago(20160), personas: ["Researcher"]),
                    ],
                    tools: ConnectorToolsInfo(
                        read: ["list_prs", "get_diff", "search_code"],
                        write: ["create_comment"],
                        never: ["delete_repo", "force_push"])),
            ])
    }

    internal static func customURLConnector(url rawURL: String, name: String?) throws -> ConnectorInfo {
        let trimmed = rawURL.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let parsed = URL(string: trimmed), let host = parsed.host(), !host.isEmpty,
            parsed.scheme == "https" || (parsed.scheme == "http" && ["localhost", "127.0.0.1", "::1"].contains(host))
        else { throw FfiError.Http(status: 400, text: "\"\(trimmed)\" isn't an https URL (plain http on localhost only)") }
        let slug = (name?.trimmingCharacters(in: .whitespacesAndNewlines)).flatMap { $0.isEmpty ? nil : $0 }
            ?? host.lowercased().map { $0.isLetter || $0.isNumber ? $0 : "-" }.reduce(into: "") { $0.append($1) }
        return ConnectorInfo(
            name: slug, label: slug, publisher: "", source: "typed", reviewed: false, host: host,
            leaves: "", checked: nil, auth: "none", enabled: true, accounts: [],
            tools: ConnectorToolsInfo(read: [], write: [], never: []))
    }
}
