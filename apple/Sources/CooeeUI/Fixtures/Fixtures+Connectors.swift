// Demo connectors.
import CooeeFFI
import Foundation

extension FixtureService: ConnectorService {
    public func setPersonaConnectors(personaId: String, picks: [ConnectorPick]) async throws -> PersonaDetail {
        store.with { s in
            if let idx = s.personas.firstIndex(where: { $0.id == personaId }) {
                s.personas[idx].mcp = picks
                return s.personas[idx]
            }
            return s.personas[0]
        }
    }

    public func connectors() async throws -> ConnectorsData { store.with { $0.connectors } }

    public func addConnector(catalogue: String) async throws {
        try store.with { s in
            if let idx = s.connectors.catalogue.firstIndex(where: { $0.name == catalogue }) {
                s.connectors.connectors.append(s.connectors.catalogue.remove(at: idx))
            } else if !s.connectors.connectors.contains(where: { $0.name == catalogue && $0.reviewed }) {
                throw FfiError.Http(status: 400, text: "the catalogue has no \(catalogue)")
            }
        }
    }

    public func addConnectorUrl(url: String, name: String?) async throws {
        let item = try Fixtures.customURLConnector(url: url, name: name)
        store.with { s in
            if !s.connectors.connectors.contains(where: { $0.name == item.name }) {
                s.connectors.connectors.append(item)
            }
        }
    }

    public func removeConnector(name: String) async throws {
        store.with { s in
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == name }) {
                var item = s.connectors.connectors.remove(at: idx)
                item.accounts = []
                if item.reviewed { s.connectors.catalogue.append(item) }
            }
        }
    }

    public func connectorSignin(name: String, account: String, origin: String) async throws -> ConnectorSignInInfo {
        let connector = store.with { s in s.connectors.connectors.first { $0.name == name } }
        if connector?.auth == "none" {
            throw FfiError.Http(status: 400, text: "\(name) needs no sign-in")
        }
        return ConnectorSignInInfo(
            flow: "flow-\(name)", help: "Paste your API token from \(name).", open: "https://auth.example/\(name)", until: "cooee")
    }

    public func connectorToken(name: String, flow: String, value: String) async throws {
        store.with { s in
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == name }) {
                s.connectors.connectors[idx].accounts = [
                    ConnectorAccountInfo(name: "default", state: "signed_in", why: nil, scopes: ["read"], since: Fixtures.ago(0), personas: []),
                ]
            }
        }
    }

    public func connectorClient(name: String, id: String, secret: String?) async throws {}

    public func connectorFlow(flow: String) async throws -> ConnectorFlowInfo {
        let connector = flow.replacing("flow-", with: "")
        store.with { s in
            if let idx = s.connectors.connectors.firstIndex(where: { $0.name == connector }),
                s.connectors.connectors[idx].accounts.isEmpty
            {
                s.connectors.connectors[idx].accounts = [
                    ConnectorAccountInfo(name: "default", state: "signed_in", why: nil, scopes: ["read"], since: Fixtures.ago(0), personas: []),
                ]
            }
        }
        return ConnectorFlowInfo(state: "signed_in", connector: connector, account: "default", why: nil)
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
