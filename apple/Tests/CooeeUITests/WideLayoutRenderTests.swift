// Renders the wide iPad layout off screen with the real 3D birds, in light and dark. Runs on the Mac test host.
#if os(macOS)
    import CooeeFFI
    import Foundation
    import SwiftUI
    import Testing

    @testable import CooeeUI

    @MainActor
    private func warmBirds(dark: Bool) async -> Int {
        var rendered = 0
        for bird in Fixtures.sessions.pinned {
            let f = StageFrame(
                species: bird.persona.bird.species, colorway: bird.persona.bird.colorway, mood: bird.mood,
                elapsedSecs: 0.5, audioLevel: 0, dark: dark)
            if await BirdPictures.shared.draw(f, px: 152) != nil { rendered += 1 }
        }
        for row in Fixtures.sessions.rows {
            let f = StageFrame(
                species: row.bird.species, colorway: row.bird.colorway, mood: row.mood,
                elapsedSecs: 0.5, audioLevel: 0, dark: dark)
            if await BirdPictures.shared.draw(f, px: 88) != nil { rendered += 1 }
        }
        let headers: [(PersonaBird, BirdMood)] = [
            (Fixtures.analyst.bird, .working),
            (Fixtures.researcher.bird, .idle),
            (Fixtures.planner.bird, .idle),
        ]
        for (bird, mood) in headers {
            let f = StageFrame(
                species: bird.species, colorway: bird.colorway, mood: mood,
                elapsedSecs: 0.5, audioLevel: 0, dark: dark)
            if await BirdPictures.shared.draw(f, px: 176) != nil { rendered += 1 }
        }
        return rendered
    }

    @MainActor
    private func renderWide(app: AppModel, scheme: ColorScheme) -> CGImage? {
        let view = RootView(app: app, still: true)
            .environment(\.colorScheme, scheme)
            .frame(width: 1366, height: 1024)
        let renderer = ImageRenderer(content: view)
        renderer.scale = 1
        renderer.proposedSize = ProposedViewSize(width: 1366, height: 1024)
        return renderer.cgImage
    }

    @MainActor
    private func fixtureApp(chatId: String?) async throws -> AppModel {
        let service = FixtureService()
        let app = AppModel(service: service)
        await app.refresh()
        if let chatId, let row = app.sessions.rows.first(where: { $0.id == chatId }) {
            app.open(row)
            if let chat = app.chat {
                let page = try await service.page(thread: row.id, around: nil, before: 50)
                chat.show(page)
                if chat.workingSince != nil {
                    chat.workingSince = Date.now.addingTimeInterval(-72)
                }
            }
        }
        return app
    }

    @MainActor @Test func wideLayoutRendersWithBirdsInLightAndDark() async throws {
        let darkBirds = await warmBirds(dark: true)
        let lightBirds = await warmBirds(dark: false)
        #expect(darkBirds > 0 && lightBirds > 0)

        for chatId in [nil, "t-analyst", "t-researcher"] {
            let app = try await fixtureApp(chatId: chatId)
            for scheme in [ColorScheme.dark, .light] {
                let image = try #require(renderWide(app: app, scheme: scheme))
                #expect(image.width == 1366 && image.height == 1024)
            }
        }
    }
#endif
