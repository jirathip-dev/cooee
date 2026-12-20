// Settings › Sign-ins (`docs/design/v2-settings`): provider account groups, status pills, provider usage windows
// (using each provider's own window names + reset countdown), Check now, Add account, Sign out, and inline shed
// CLI login terminal screen with clickable auth links and code Send / Cancel.
import CooeeFFI
import SwiftUI

public struct SignInsView: View {
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL
    @Bindable var model: SettingsModel

    @State private var codeInput = ""

    public init(model: SettingsModel) {
        self.model = model
    }

    private var groupedProviders: [(provider: String, title: String, rows: [SignInRow])] {
        var order: [String] = []
        var byProvider: [String: [SignInRow]] = [:]
        for row in model.signins {
            if byProvider[row.provider] == nil { order.append(row.provider) }
            byProvider[row.provider, default: []].append(row)
        }
        return order.map { key in
            let rows = byProvider[key] ?? []
            return (key, rows.first?.title ?? key.capitalized, rows)
        }
    }

    public var body: some View {
        SettingsPage {
            headerRow
            if let provider = model.activeLoginProvider {
                activeLoginCard(provider: provider)
            }
            ForEach(groupedProviders, id: \.provider) { group in
                GroupCard(group.title, trailing: "+ Add account", trailingAction: {
                    Task { await model.startLogin(provider: group.provider, account: nil, addNew: true) }
                }) {
                    ForEach(Array(group.rows.enumerated()), id: \.element.id) { idx, row in
                        if idx > 0 { Hairline() }
                        accountRow(row)
                    }
                }
            }
            if let problem = model.problem {
                Text(problem).ui(13, .regular, look).foregroundStyle(look.palette.red)
            }
        }
        .task { await model.loadSignIns() }
    }

    private var headerRow: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text("Sign-ins").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
                Text("Provider accounts managed on your Mac.").ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
            Spacer()
            ActionPill(
                title: model.checkingLogins ? "Checking…" : "Check now",
                symbol: "arrow.clockwise",
                disabled: model.checkingLogins
            ) {
                Task { await model.checkLogins() }
            }
        }
    }

    private func accountRow(_ row: SignInRow) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 8) {
                        Text(row.account.isEmpty ? row.title : row.account)
                            .ui(15, .semibold, look)
                            .foregroundStyle(look.palette.foreground)
                        BadgePill(text: stateLabel(row.state), tone: stateColor(row.state))
                    }
                    if let who = row.who, !who.isEmpty {
                        Text(who).ui(13, .regular, look).foregroundStyle(look.palette.mute)
                    } else if row.state == .signedOut {
                        Text("Not signed in").ui(13, .regular, look).foregroundStyle(look.palette.mute)
                    }
                }
                Spacer()
                if row.state == .signedOut || row.state == .drifted {
                    ActionPill(title: "Sign in", prominent: true) {
                        Task { await model.startLogin(provider: row.provider, account: row.account, addNew: false) }
                    }
                } else {
                    ActionPill(title: "Sign out", tint: look.palette.mute) {
                        Task { await model.signOut(provider: row.provider, account: row.account) }
                    }
                }
            }
            if !row.windows.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(row.windows, id: \.id) { window in
                        usageRow(window)
                    }
                }
            }
        }
        .padding(14)
    }

    private func usageRow(_ window: UsageWindow) -> some View {
        let pct = min(100, Int(window.usedPct))
        let fill: Color = pct >= 95 ? look.palette.red : pct >= 75 ? look.palette.amber : look.palette.lead
        return VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(window.id).ui(12, .medium, look).foregroundStyle(look.palette.mute)
                Spacer()
                if let reset = PanelDates.resetLabel(window.resetsAt) {
                    Text("\(pct)% · \(reset)").ui(12, .regular, look).foregroundStyle(look.palette.mute)
                } else {
                    Text("\(pct)%").ui(12, .regular, look).foregroundStyle(look.palette.mute)
                }
            }
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    RoundedRectangle(cornerRadius: look.radius(3))
                        .fill(look.palette.line)
                    RoundedRectangle(cornerRadius: look.radius(3))
                        .fill(fill)
                        .frame(width: geo.size.width * CGFloat(pct) / 100)
                }
            }
            .frame(height: 6)
        }
    }

    private func activeLoginCard(provider: String) -> some View {
        GroupCard("Signing in to \(provider.capitalized)", trailing: "Cancel", trailingAction: {
            Task { await model.cancelLogin() }
        }) {
            VStack(alignment: .leading, spacing: 12) {
                if let screen = model.loginScreen {
                    Text(screen.screen.isEmpty ? "Starting sign-in…" : screen.screen)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Color.hex(0x30d158))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(12)
                        .background(Color.hex(0x0b0e0c), in: RoundedRectangle(cornerRadius: look.radius(10)))
                    if !screen.links.isEmpty {
                        ForEach(screen.links, id: \.self) { raw in
                            if let url = URL(string: raw) {
                                Button { openURL(url) } label: {
                                    Text(raw).ui(13, .medium, look).foregroundStyle(look.palette.link).lineLimit(1)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                    if let why = screen.why, !why.isEmpty {
                        Text(why).ui(12, .regular, look).foregroundStyle(look.palette.amber)
                    }
                }
                HStack(spacing: 8) {
                    TextField("Paste verification code or answer…", text: $codeInput)
                        .textFieldStyle(.plain)
                        .ui(14, .regular, look)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .surface(look, radius: 12, interactive: true)
                        .onSubmit(sendCode)
                    ActionPill(title: "Send", prominent: true, disabled: codeInput.trimmingCharacters(in: .whitespaces).isEmpty) {
                        sendCode()
                    }
                }
            }
            .padding(14)
        }
    }

    private func sendCode() {
        let value = codeInput
        codeInput = ""
        Task { await model.sendLoginCode(value) }
    }

    private func stateLabel(_ state: AccountState) -> String {
        switch state {
        case .ready: "Ready"
        case .limited: "Limited"
        case .drifted: "Needs sign-in"
        case .signedOut: "Signed out"
        }
    }

    private func stateColor(_ state: AccountState) -> Color {
        switch state {
        case .ready: look.palette.green
        case .limited: look.palette.amber
        case .drifted: look.palette.amber
        case .signedOut: look.palette.mute
        }
    }
}
