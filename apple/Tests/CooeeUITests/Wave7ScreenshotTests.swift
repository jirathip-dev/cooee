// macOS still-render verification & PNG capture (`COOEE_WRITE_SHOTS=1`) for Wave 7 screens using the real Rust
// `wgpu` Metal offscreen bird renderer (`BirdPictures` -> `BirdOffscreen`).
#if os(macOS)
    import AppKit
    import CooeeFFI
    import Foundation
    import SwiftUI
    import Testing

    @testable import CooeeUI

    @MainActor
    private func renderView<V: View>(
        _ view: V,
        width: CGFloat,
        height: CGFloat,
        scheme: ColorScheme,
        mode: LookMode = .modern
    ) -> CGImage? {
        let look = Look(palette: .cooee(scheme), mode: mode, still: true)
        let framed = view
            .environment(\.look, look)
            .environment(\.colorScheme, scheme)
            .frame(width: width, height: height)
        let renderer = ImageRenderer(content: framed)
        renderer.scale = 1
        renderer.proposedSize = ProposedViewSize(width: width, height: height)
        return renderer.cgImage
    }

    @MainActor
    private func writeWave7PNG(_ image: CGImage, named name: String) throws {
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
        let dir = root.appendingPathComponent("docs/screenshots/wave7")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let rep = NSBitmapImageRep(cgImage: image)
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: dir.appendingPathComponent(name))
    }

    @MainActor
    private func warmWave7Birds() async {
        let birds: [(PersonaBird, BirdMood, UInt32)] = [
            (Fixtures.chief.bird, .idle, 152),
            (Fixtures.analyst.bird, .working, 152),
            (Fixtures.analyst.bird, .working, 176),
            (Fixtures.analyst.bird, .idle, 160),
            (Fixtures.researcher.bird, .needsYou, 152),
            (Fixtures.planner.bird, .idle, 88),
            (Fixtures.manager.bird, .idle, 88),
        ]
        for dark in [true, false] {
            for (bird, mood, px) in birds {
                let frame = StageFrame(
                    species: bird.species, colorway: bird.colorway, mood: mood,
                    elapsedSecs: 0.5, audioLevel: 0, dark: dark)
                _ = await BirdPictures.shared.draw(frame, px: px)
            }
        }
    }

    @MainActor @Test func wave7ScreensRenderCleanlyOnMac() async throws {
        await warmWave7Birds()
        let write = ProcessInfo.processInfo.environment["COOEE_WRITE_SHOTS"] == "1"
        let service = FixtureService()

        // 1. 3-column list · chat · Persona Panel (dark + light)
        let app = AppModel(service: service)
        await app.refresh()
        if let row = app.sessions.rows.first(where: { $0.id == "t-analyst" }) {
            app.open(row)
            if let chat = app.chat {
                let page = try await service.page(thread: row.id, around: nil, before: 50)
                chat.show(page)
                chat.workingSince = Date.now.addingTimeInterval(-72)
            }
        }
        let panelModel = PersonaPanelModel(personaId: "analyst", threadId: "t-analyst", service: service)
        await panelModel.load()
        for (suffix, scheme) in [("dark", ColorScheme.dark), ("light", ColorScheme.light)] {
            let look = Look(palette: .cooee(scheme), mode: .modern, still: true)
            let threeCol = HStack(spacing: 0) {
                SessionsView(app: app).frame(width: 340)
                Rectangle().fill(look.palette.edge).frame(width: 1)
                if let chat = app.chat { ChatView(chat: chat, openPanel: {}, panelOpen: true) }
                Rectangle().fill(look.palette.edge).frame(width: 1)
                PersonaPanelView(
                    model: panelModel, service: service,
                    onNewChat: { _ in }, onOpenTerminal: {}, onOpenSignIns: {}, onChanged: {}
                )
                .frame(width: 360)
            }
            let img = try #require(renderView(threeCol, width: 1440, height: 900, scheme: scheme))
            #expect(img.width == 1440 && img.height == 900)
            if write { try writeWave7PNG(img, named: "mac-persona-panel-\(suffix).png") }
        }

        // 2. Agent Picker (Mac icon rail + amber Codex gaps)
        let picker = AgentPickerView(
            personaName: "Analyst", selectedAgent: "codex", selectedAccount: "personal",
            selectedModel: "gpt-5.5", agents: Fixtures.sampleAgents(), models: Fixtures.sampleModels(),
            onPick: { _, _, _ in }, onSignIn: {})
        let pickerImg = try #require(renderView(picker, width: 640, height: 480, scheme: .dark))
        if write { try writeWave7PNG(pickerImg, named: "mac-agent-picker-dark.png") }

        // 3. Rules view (strictest first + amber gap note + Anything else)
        let rulesModel = RulesModel(
            personaId: "analyst", personaName: "Analyst",
            agent: Fixtures.sampleAgents().first { $0.id == "codex" }, service: service)
        await rulesModel.load()
        let rulesImg = try #require(renderView(RulesView(model: rulesModel), width: 640, height: 640, scheme: .dark))
        if write { try writeWave7PNG(rulesImg, named: "mac-rules-dark.png") }

        // 4. Settings v2: Sign-ins, Devices, Connectors, Terminal
        let settings = SettingsModel(service: service)
        await settings.loadAll()
        let term = TerminalModel(service: service)
        await term.load()

        for (section, filename) in [
            (SettingsSection.signins, "mac-settings-signins-dark.png"),
            (SettingsSection.devices, "mac-settings-devices-dark.png"),
            (SettingsSection.connectors, "mac-settings-connectors-dark.png"),
        ] {
            let view = SettingsView(app: app, settings: settings, terminal: term, initial: section)
            let img = try #require(renderView(view, width: 900, height: 660, scheme: .dark))
            if write { try writeWave7PNG(img, named: filename) }
        }

        let termImg = try #require(renderView(TerminalView(model: term), width: 820, height: 520, scheme: .dark))
        if write { try writeWave7PNG(termImg, named: "mac-terminal-dark.png") }

        // 5. Pairing view
        let pairModel = PairingModel(device: "iPhone") { _, _ in }
        let pairImg = try #require(renderView(PairingView(model: pairModel), width: 540, height: 580, scheme: .dark))
        if write { try writeWave7PNG(pairImg, named: "mac-pairing-dark.png") }
    }
#endif
