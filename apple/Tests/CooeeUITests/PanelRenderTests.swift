// Renders the panel, model picker, rules, settings and pairing screens off screen. Runs on the Mac test host.
#if os(macOS)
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
        scheme: ColorScheme
    ) -> CGImage? {
        let look = Look(palette: .cooee(scheme), still: true)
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
    private func warmBirds() async {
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

    @MainActor @Test func panelsAndSettingsRender() async throws {
        await warmBirds()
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
        for scheme in [ColorScheme.dark, .light] {
            let look = Look(palette: .cooee(scheme), still: true)
            let threeCol = HStack(spacing: 0) {
                SessionsView(app: app).frame(width: 340)
                Rectangle().fill(look.palette.edge).frame(width: 1)
                if let chat = app.chat { ChatView(chat: chat, openPanel: {}, panelOpen: true) }
                Rectangle().fill(look.palette.edge).frame(width: 1)
                PersonaPanelView(
                    model: panelModel,
                    onNewChat: { _ in }, onChanged: {}, onRemoved: {}
                )
                .frame(width: 360)
            }
            let img = try #require(renderView(threeCol, width: 1366, height: 1024, scheme: scheme))
            #expect(img.width == 1366 && img.height == 1024)
        }

        // The routine sheet, on a schedule and waiting for a web request
        for id in ["rt-3", "rt-2"] {
            let sheet = try await service.routine(id: id)
            let routine = RoutineEditor(sheet: sheet, thread: nil, bot: "Chief", service: service, changed: { _ in })
            for scheme in [ColorScheme.dark, .light] {
                #expect(renderView(RoutineSheetView(routine: routine), width: 390, height: 800, scheme: scheme) != nil)
            }
        }

        // 2. The bot sheet: new, made, and Chief
        for id in [nil, "analyst", "chief"] {
            let bot = BotEditor(sheet: try await service.botSheet(id: id), service: service, saved: { _ in })
            for scheme in [ColorScheme.dark, .light] {
                #expect(renderView(BotSheetView(bot: bot), width: 390, height: 800, scheme: scheme) != nil)
            }
        }

        // 3. Rules view (strictest first + amber gap note + Anything else)
        let rulesModel = RulesModel(
            personaId: "analyst", personaName: "Analyst",
            agent: Fixtures.sampleAgents().first { $0.id == "codex" }, service: service)
        await rulesModel.load()
        #expect(renderView(RulesView(model: rulesModel), width: 640, height: 640, scheme: .dark) != nil)

        // Memory: the notes, and one to edit
        let memory = panelModel.memory
        for scheme in [ColorScheme.dark, .light] {
            #expect(renderView(MemorySheet(model: memory, name: "Analyst"), width: 390, height: 800, scheme: scheme) != nil)
            let note = NoteSheet(model: memory, name: "Analyst", note: memory.notes.first)
            #expect(renderView(note, width: 390, height: 400, scheme: scheme) != nil)
        }

        // Connectors: what the bot may use, one of them, and adding one
        let connectors = panelModel.connectors
        for scheme in [ColorScheme.dark, .light] {
            let pages: [any View] = [
                PersonaConnectorsView(model: connectors, bot: "Analyst"),
                BotConnectorView(model: connectors, bot: "Analyst", name: "linear"),
                AddConnectorSheet(model: connectors.connectors),
                ConnectorEntryView(name: "linear", model: connectors.connectors),
                ConnectorTokenSheet(label: "GitHub", connector: "github", model: connectors.connectors),
            ]
            for page in pages {
                #expect(renderView(AnyView(page), width: 390, height: 800, scheme: scheme) != nil)
            }
        }

        // Skills: the ways to add one, one from a link, and one to edit
        let skills = panelModel.skills
        await skills.edit(try #require(skills.rows.first), bot: "Analyst")
        skills.teach(thread: "t-analyst", bot: "Analyst")
        let (skill, teacher) = (try #require(skills.open), try #require(skills.teaching))
        for scheme in [ColorScheme.dark, .light] {
            #expect(renderView(TeachSheet(teacher: teacher), width: 390, height: 800, scheme: scheme) != nil)
            #expect(renderView(SkillLinkSheet(teacher: teacher), width: 390, height: 400, scheme: scheme) != nil)
            #expect(renderView(SkillSheet(skill: skill), width: 390, height: 800, scheme: scheme) != nil)
        }
        teacher.link = "https://skills.sh/acme/skills/packing-light"
        await teacher.read()
        #expect(renderView(SkillLinkSheet(teacher: teacher), width: 390, height: 600, scheme: .dark) != nil)

        // 4. Settings: each page beside the list, and the list alone
        let settings = SettingsModel(service: service)
        await settings.loadAll()

        for scheme in [ColorScheme.dark, .light] {
            for section in SettingsSection.allCases {
                let view = SettingsView(app: app, settings: settings, wide: true, initial: section)
                #expect(renderView(view, width: 900, height: 660, scheme: scheme) != nil)
            }
            let list = SettingsList(settings: settings, push: app.push) { _ in }
            #expect(renderView(list, width: 390, height: 300, scheme: scheme) != nil)
        }

        // Sign-ins: each kind of card
        for provider in ["codex", "claude"] {
            let model = SignInsModel(service: service)
            await model.load()
            await model.start(provider: provider, account: "default")
            while model.card?.screen.step == .starting { await Task.yield() }
            model.stopPolling()
            for scheme in [ColorScheme.dark, .light] {
                #expect(renderView(SignInsView(model: model), width: 390, height: 700, scheme: scheme) != nil)
            }
        }

        // 5. Pairing view
        let pairModel = PairingModel(device: "iPhone") { _, _ in }
        #expect(renderView(PairingView(model: pairModel), width: 540, height: 580, scheme: .dark) != nil)
    }

    @MainActor @Test func aBotsPanelShowsWhatItsFileGotWrong() async throws {
        let model = PersonaPanelModel(personaId: "analyst", service: FixtureService())
        await model.load()
        let panel = PersonaPanelView(model: model, onNewChat: { _ in }, onChanged: {}, onRemoved: {})
        let plain = try #require(renderView(panel, width: 390, height: 800, scheme: .dark))
        #expect(model.panel?.persona.warning == nil)
        model.panel?.persona.warning = "agent.toml has a setting this Cooee doesn’t know: “fuse”."
        let warned = try #require(renderView(panel, width: 390, height: 800, scheme: .dark))
        #expect(plain.dataProvider?.data != warned.dataProvider?.data)
    }
#endif
