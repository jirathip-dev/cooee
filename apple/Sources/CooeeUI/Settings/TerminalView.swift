// Shed Terminal view (ported from legacy `bfc02d16` Terminal.swift): shell tabs, `+ New shell`, green-on-black
// monospaced screen (`#0B0E0C` / `#30D158`) with `▍` cursor, read-only guard on agent terminals, Locked + Passkey
// Unlock state, keyboard input bar, and iOS key row (`esc tab ctrl ← ↑ ↓ → / | ~ -`) with latching `ctrl`.
import CooeeFFI
import SwiftUI

public struct TerminalView: View {
    @Environment(\.look) private var look
    @Bindable var model: TerminalModel
    var onClose: (() -> Void)?

    @State private var inputText = ""

    private static let terminalBg = Color.hex(0x0b0e0c)
    private static let terminalFg = Color.hex(0x30d158)
    private static let quickPunctuation = ["/", "|", "~", "-"]

    public init(model: TerminalModel, onClose: (() -> Void)? = nil) {
        self.model = model
        self.onClose = onClose
    }

    public var body: some View {
        VStack(spacing: 0) {
            tabBar
            Hairline(inset: 0)
            if model.locked {
                lockedState
            } else {
                screenBody
                if model.isReadOnly, model.activeShell != nil {
                    readOnlyBar
                } else if model.activeShell != nil {
                    inputBar
                    keyStrip
                }
            }
        }
        .background(Self.terminalBg)
        .task { await model.load() }
        .onDisappear { model.detach() }
    }

    private var tabBar: some View {
        let chips = HStack(spacing: 6) {
            ForEach(model.shells, id: \.name) { shell in
                tabChip(shell)
            }
        }
        return HStack(spacing: 8) {
            if look.still {
                chips
                Spacer()
            } else {
                ScrollView(.horizontal) { chips }.scrollIndicators(.hidden)
            }
            ActionPill(title: "New shell", symbol: "plus", prominent: true, disabled: model.busy || model.locked) {
                Task { await model.newShell() }
            }
            if let onClose {
                ActionPill(title: "Done", action: onClose)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(look.palette.background)
    }

    private func tabChip(_ shell: TerminalShellInfo) -> some View {
        let active = model.selected == shell.name
        return HStack(spacing: 6) {
            Button {
                Task { await model.select(shell.name) }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: shell.owner ? "terminal" : "eye")
                        .font(.system(size: 11))
                        .foregroundStyle(shell.owner ? look.palette.green : look.palette.mute)
                    Text(shell.name)
                        .ui(13, active ? .semibold : .regular, look)
                        .foregroundStyle(active ? look.palette.foreground : look.palette.mute)
                        .lineLimit(1)
                }
            }
            .buttonStyle(.plain)
            if shell.owner {
                Button {
                    Task { await model.closeShell(shell.name) }
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(look.palette.mute)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Close \(shell.name)")
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(
            active ? look.palette.lead.opacity(look.palette.dark ? 0.22 : 0.14) : look.cardFill,
            in: RoundedRectangle(cornerRadius: look.radius(10)))
    }

    private var screenBody: some View {
        let linesView = VStack(alignment: .leading, spacing: 3) {
            if model.shells.isEmpty && !model.busy {
                Text("No active terminals. Start a new shell to run commands on your Mac.")
                    .font(.system(size: 13, design: .monospaced))
                    .foregroundStyle(Self.terminalFg.opacity(0.65))
            } else {
                let showCursor = !model.isReadOnly
                ForEach(0..<max(1, model.screen.lines.count), id: \.self) { idx in
                    Text(model.screen.renderedLine(at: idx, showCursor: showCursor))
                        .font(.system(size: 13, design: .monospaced))
                        .foregroundStyle(Self.terminalFg)
                        .textSelection(.enabled)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(14)

        return GeometryReader { geo in
            if look.still {
                linesView.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).clipped()
            } else {
                ScrollView([.vertical, .horizontal]) { linesView }
                    .onChange(of: geo.size) { _, size in
                        let cols = max(40, Int((size.width - 28) / 8))
                        let rows = max(12, Int((size.height - 28) / 18))
                        Task { await model.resize(cols: cols, rows: rows) }
                    }
            }
        }
    }

    private var lockedState: some View {
        VStack(spacing: 14) {
            Image(systemName: "lock.shield.fill")
                .font(.system(size: 38))
                .foregroundStyle(look.palette.amber)
            Text("Terminal locked").ui(18, .semibold, look).foregroundStyle(.white)
            Text(model.problem ?? "Confirm with your passkey to open a shell on your Mac.")
                .ui(13, .regular, look)
                .foregroundStyle(look.palette.mute)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 320)
            ActionPill(title: "Unlock with Passkey", symbol: "faceid", prominent: true, disabled: model.busy) {
                Task { await model.unlock() }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(24)
    }

    private var readOnlyBar: some View {
        HStack(spacing: 8) {
            Image(systemName: "eye").foregroundStyle(look.palette.amber)
            Text("Read-only agent terminal · switch to an owner shell or tap New shell to type.")
                .ui(12, .medium, look)
                .foregroundStyle(look.palette.mute)
            Spacer()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(look.palette.background)
    }

    private var inputBar: some View {
        let prompt = model.ctrlLatched ? "Ctrl + key…" : "Type command…"
        return HStack(spacing: 8) {
            Group {
                if look.still {
                    Text(inputText.isEmpty ? prompt : inputText)
                        .font(.system(size: 14, design: .monospaced))
                        .foregroundStyle(Self.terminalFg.opacity(0.6))
                        .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    TextField(prompt, text: $inputText)
                        .textFieldStyle(.plain)
                        .font(.system(size: 14, design: .monospaced))
                        .foregroundStyle(Self.terminalFg)
                        .onSubmit(submitLine)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(Color.white.opacity(0.06), in: RoundedRectangle(cornerRadius: look.radius(10)))
            ActionPill(title: "Send", prominent: true) { submitLine() }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(look.palette.background)
    }

    private var keyStrip: some View {
        let keys = HStack(spacing: 6) {
            keyButton("esc") { Task { await model.sendKeys([TerminalKey.escape.rawValue]) } }
            keyButton("tab") { Task { await model.sendKeys([TerminalKey.tab.rawValue]) } }
            keyButton("ctrl", active: model.ctrlLatched) { model.ctrlLatched.toggle() }
            keyButton("←") { Task { await model.sendKeys([TerminalKey.left.rawValue]) } }
            keyButton("↑") { Task { await model.sendKeys([TerminalKey.up.rawValue]) } }
            keyButton("↓") { Task { await model.sendKeys([TerminalKey.down.rawValue]) } }
            keyButton("→") { Task { await model.sendKeys([TerminalKey.right.rawValue]) } }
            ForEach(Self.quickPunctuation, id: \.self) { ch in
                keyButton(ch) { Task { await model.sendText(ch) } }
            }
            keyButton("C-c") { Task { await model.sendKeys(["ctrl+c"]) } }
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 10)

        return Group {
            if look.still {
                keys.frame(maxWidth: .infinity, alignment: .leading)
            } else {
                ScrollView(.horizontal) { keys }.scrollIndicators(.hidden)
            }
        }
        .background(look.palette.background)
    }

    private func keyButton(_ label: String, active: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(label)
                .font(.system(size: 12, weight: .semibold, design: .monospaced))
                .foregroundStyle(active ? .black : Self.terminalFg)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(
                    active ? Self.terminalFg : Color.white.opacity(0.08),
                    in: RoundedRectangle(cornerRadius: look.radius(8)))
        }
        .buttonStyle(.plain)
    }

    private func submitLine() {
        let text = inputText
        inputText = ""
        let wasCtrl = model.ctrlLatched
        Task {
            if !text.isEmpty { await model.sendText(text) }
            if !wasCtrl { await model.sendKeys([TerminalKey.enter.rawValue]) }
        }
    }
}
