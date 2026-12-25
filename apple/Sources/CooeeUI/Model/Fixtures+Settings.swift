// Wave 7 fixtures: personas, agents, models, rules, sign-ins, devices, pairing asks, passkeys, connectors and shells.
import CooeeFFI
import Foundation

extension Fixtures {
    public static func personaDetails() -> [PersonaDetail] {
        [
            PersonaDetail(
                id: "chief", name: "Chief", chief: true, bird: chief.bird, avatar: "bird-galah-0",
                character: "Steady coordinator who keeps routines, reminders and teams moving.",
                instructions: "Keep answers short and escalate risky runs for confirmation.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/workspace", agent: "claude", model: "claude-sonnet-5-5", effort: "Normal",
                pinned: true, account: "work", mcp: [ConnectorPick(server: "linear", account: "work")], version: "1"),
            PersonaDetail(
                id: "analyst", name: "Analyst", chief: false, bird: analyst.bird, avatar: "bird-galah-1",
                character: "Detail-focused financial analyst who checks filings against decks.",
                instructions: "Cite exact filing tables and flag discrepancies clearly.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/research/kestrel", agent: "codex", model: "gpt-5.5", effort: "Normal",
                pinned: true, account: "personal", mcp: [ConnectorPick(server: "linear", account: "work")], version: "1"),
            PersonaDetail(
                id: "researcher", name: "Researcher", chief: false, bird: researcher.bird, avatar: "bird-cockatoo-2",
                character: "Primary-source researcher reading EDGAR filings and papers.",
                instructions: "Always verify numbers directly from source documents.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/research", agent: "claude", model: "claude-sonnet-5-5", effort: "High",
                pinned: true, account: "work", mcp: [ConnectorPick(server: "github", account: "personal")], version: "1"),
            PersonaDetail(
                id: "planner", name: "Planner", chief: false, bird: planner.bird, avatar: "bird-galah-2",
                character: "Calm weekly planner protecting deep-work blocks.",
                instructions: "Keep plans realistic and highlight deadlines first.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/notes", agent: "claude", model: "", effort: "Normal",
                pinned: false, account: "work", mcp: [], version: "1"),
            PersonaDetail(
                id: "manager", name: "Account Manager", chief: false, bird: manager.bird, avatar: "bird-budgie-3",
                character: "Tracks renewals and customer follow-ups.",
                instructions: "Keep renewal dates and owners crisp.",
                style: .chat, whoCanMessage: .anyone,
                folder: "~/accounts", agent: "claude", model: "", effort: "Normal",
                pinned: false, account: "work", mcp: [], version: "1"),
        ]
    }

    public static func sampleAgents() -> [AgentOption] {
        [
            AgentOption(
                id: "claude", name: "Claude Code", icon: "claude", provider: "anthropic",
                efforts: ["Low", "Normal", "High"], gaps: [], signIn: .ready),
            AgentOption(
                id: "codex", name: "Codex", icon: "codex", provider: "openai",
                efforts: ["Low", "Normal", "High"],
                gaps: [
                    AgentGap(kind: .fetch, words: "Codex never asks before fetching the web"),
                    AgentGap(kind: .search, words: "Codex never asks before searching"),
                ],
                signIn: .ready),
            AgentOption(
                id: "gemini", name: "Gemini CLI", icon: "gemini", provider: "google",
                efforts: ["Normal"], gaps: [], signIn: .signedOut),
        ]
    }

    public static func sampleModels() -> [ModelOffer] {
        [
            ModelOffer(agent: "claude", account: "work", seen: ago(5), models: [
                ModelEntry(id: "claude-sonnet-5-5", name: "Sonnet 5.5"),
                ModelEntry(id: "claude-opus-5-5", name: "Opus 5.5"),
                ModelEntry(id: "claude-haiku-5-5", name: "Haiku 5.5"),
            ]),
            ModelOffer(agent: "codex", account: "personal", seen: ago(10), models: [
                ModelEntry(id: "gpt-5.5", name: "GPT-5.5"),
                ModelEntry(id: "o4-mini", name: "o4-mini"),
            ]),
            ModelOffer(agent: "gemini", account: "default", seen: ago(60), models: [
                ModelEntry(id: "gemini-2.5-pro", name: "Gemini 2.5 Pro"),
            ]),
        ]
    }

    public static func sampleRules(for personaId: String) -> [RuleItem] {
        [
            RuleItem(
                id: "r-deny", effect: .deny, kind: .run, pattern: "git push --force*", folder: nil,
                by: "user", at: ago(1440), words: "Deny running git push --force*"),
            RuleItem(
                id: "r-ask", effect: .ask, kind: .edit, pattern: "~/.ssh/*", folder: nil,
                by: "starter", at: ago(2880), words: "Ask before editing ~/.ssh/*"),
            RuleItem(
                id: "r-fetch", effect: .allow, kind: .fetch, pattern: "sec.gov/*", folder: nil,
                by: "card", at: ago(180), words: "Allow fetching sec.gov/*"),
            RuleItem(
                id: "r-read", effect: .allow, kind: .read, pattern: "~/research/**",
                folder: personaId == "analyst" ? "~/research/kestrel" : "~/research",
                by: "starter", at: ago(4320), words: "Allow reading ~/research/**"),
        ]
    }

    public static func sampleSignIns() -> [SignInRow] {
        let soon = UInt64(Date.now.addingTimeInterval(2 * 3600 + 18 * 60).timeIntervalSince1970 * 1000)
        let week = UInt64(Date.now.addingTimeInterval(3 * 86400).timeIntervalSince1970 * 1000)
        return [
            SignInRow(
                id: "claude-work", provider: "claude", account: "work", title: "Claude",
                who: "alex@studio.example", folder: "~/.claude-work", state: .ready, resetsAt: nil, hot: nil,
                windows: [
                    UsageWindow(id: "5-hour window", usedPct: 38, resetsAt: soon),
                    UsageWindow(id: "7-day window", usedPct: 62, resetsAt: week),
                ],
                readAt: ago(2)),
            SignInRow(
                id: "codex-personal", provider: "codex", account: "personal", title: "Codex",
                who: "alex@personal.example", folder: "~/.codex", state: .limited, resetsAt: soon, hot: "5h",
                windows: [UsageWindow(id: "5-hour limit", usedPct: 100, resetsAt: soon)],
                readAt: ago(1)),
            SignInRow(
                id: "gemini-default", provider: "gemini", account: "default", title: "Gemini",
                who: nil, folder: nil, state: .signedOut, resetsAt: nil, hot: nil, windows: [], readAt: nil),
        ]
    }

    public static func sampleDevices() -> [DeviceInfo] {
        [
            DeviceInfo(id: "d-mac", label: "Mac Studio", created: ago(43200), used: ago(0), me: true, by: "Mac"),
            DeviceInfo(id: "d-phone", label: "Alex's iPhone", created: ago(14400), used: ago(12), me: false, by: "iPhone"),
        ]
    }

    public static func samplePairAsks() -> [PairAskInfo] {
        [PairAskInfo(id: "ask-1", word: "maple", label: "iPad Air", at: ago(1))]
    }

    public static func samplePasskeys() -> [PasskeyInfo] {
        [
            PasskeyInfo(id: "pk-mac", label: "Mac Studio · Touch ID", created: ago(43200), used: ago(5), mine: true),
            PasskeyInfo(id: "pk-phone", label: "Alex's iPhone · Face ID", created: ago(14400), used: ago(30), mine: false),
        ]
    }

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

    public static func sampleTerminals() -> [TerminalShellInfo] {
        [
            TerminalShellInfo(name: "owner-1", owner: true, cmd: "/bin/zsh", state: "running"),
            TerminalShellInfo(name: "coder · cooee", owner: false, cmd: "cargo test --workspace", state: "running"),
        ]
    }

    public static func sampleTerminalLines(for name: String) -> [String] {
        if name == "owner-1" {
            return [
                "alex@mac-studio ~/research/kestrel % ls -la",
                "total 48",
                "-rw-r--r--  1 alex  staff  14820 Apr 12 09:14 10q-kestrel.htm",
                "-rw-r--r--  1 alex  staff   2310 Apr 12 09:20 check_revenue.py",
                "alex@mac-studio ~/research/kestrel % ",
            ]
        }
        return [
            "   Compiling cooee-core v0.1.0",
            "   Compiling cooee-server v0.1.0",
            "test result: ok. 142 passed; 0 failed; 0 ignored",
        ]
    }
}

internal final class FixtureStore: @unchecked Sendable {
    private let lock = NSLock()
    var personas: [PersonaDetail] = Fixtures.personaDetails()
    var routines: [String: [RoutineItem]] = [
        "analyst": [
            RoutineItem(id: "rt-1", name: "Weekly Kestrel filing check", when: "Mon 09:00", on: true, url: nil, next: "Mon 09:00"),
            RoutineItem(id: "rt-2", name: "Earnings webhook watch", when: "Webhook", on: false, url: "https://mac.local/hooks/kestrel", next: nil),
        ],
        "chief": [
            RoutineItem(id: "rt-3", name: "Monday renewals digest", when: "Mon 09:00", on: true, url: nil, next: "Mon 09:00"),
        ],
    ]
    var notes: [String: [MemoryNote]] = [
        "analyst": [
            MemoryNote(id: "n-1", text: "Always compare deck revenue tables against GAAP 10-Q figures.", by: "owner", at: Fixtures.ago(1440)),
            MemoryNote(id: "n-2", text: "Kestrel fiscal year ends 31 Dec.", by: "analyst", at: Fixtures.ago(720)),
        ],
        "chief": [
            MemoryNote(id: "n-3", text: "Prefer concise bulleted morning summaries before 08:30.", by: "owner", at: Fixtures.ago(2880)),
        ],
    ]
    var skills: [String: [SkillItem]] = [
        "analyst": [SkillItem(name: "sec-edgar", description: "Fetch and parse SEC 10-Q/10-K filings")],
        "researcher": [SkillItem(name: "sec-edgar", description: "Fetch and parse SEC 10-Q/10-K filings")],
    ]
    var library: [SkillItem] = [
        SkillItem(name: "pdf-tables", description: "Extract clean markdown tables from slide decks"),
        SkillItem(name: "csv-diff", description: "Compare quarterly CSV exports row by row"),
    ]
    var rules: [String: [RuleItem]] = [:]
    var asksMode: [String: AsksModeKind] = [:]
    var signins: [SignInRow] = Fixtures.sampleSignIns()
    var devices: [DeviceInfo] = Fixtures.sampleDevices()
    var pairAsks: [PairAskInfo] = Fixtures.samplePairAsks()
    var passkeys: [PasskeyInfo] = Fixtures.samplePasskeys()
    var connectors: ConnectorsData = Fixtures.sampleConnectors()
    var terminals: [TerminalShellInfo] = Fixtures.sampleTerminals()
    var screens: [String: [String]] = [
        "owner-1": Fixtures.sampleTerminalLines(for: "owner-1"),
        "coder · cooee": Fixtures.sampleTerminalLines(for: "coder · cooee"),
    ]
    var loginOutput: [String: String] = [:]
    var terminalLocked = false

    @discardableResult
    func with<T>(_ body: (FixtureStore) throws -> T) rethrows -> T {
        lock.lock()
        defer { lock.unlock() }
        return try body(self)
    }
}
