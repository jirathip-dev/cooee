// macOS still-render verification & screenshot capture (`COOEE_WRITE_SHOTS=1`) using the real Rust `wgpu` Metal
// offscreen bird renderer (`BirdPictures` -> `BirdOffscreen`) so Mac screenshots show genuine 3D birds.
#if os(macOS)
    import AppKit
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
    private func renderMacFrame(app: AppModel, scheme: ColorScheme) -> CGImage? {
        let view = RootView(app: app, still: true)
            .environment(\.colorScheme, scheme)
            .frame(width: 1440, height: 900)
        let renderer = ImageRenderer(content: view)
        renderer.scale = 1
        renderer.proposedSize = ProposedViewSize(width: 1440, height: 900)
        return renderer.cgImage
    }

    @MainActor
    private func writePNG(_ image: CGImage, named name: String) throws {
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
        let dir = root.appendingPathComponent("docs/screenshots/wave6")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let rep = NSBitmapImageRep(cgImage: image)
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: dir.appendingPathComponent(name))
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

    @MainActor @Test func macViewsRenderWithReal3DBirdsInLightAndDark() async throws {
        let darkBirds = await warmBirds(dark: true)
        let lightBirds = await warmBirds(dark: false)
        #expect(darkBirds > 0 && lightBirds > 0)

        let write = ProcessInfo.processInfo.environment["COOEE_WRITE_SHOTS"] == "1"
        let frames: [(String, String?)] = [
            ("mac-sessions", nil),
            ("mac-chat-analyst", "t-analyst"),
            ("mac-cards", "t-researcher"),
        ]
        for (prefix, chatId) in frames {
            let app = try await fixtureApp(chatId: chatId)
            for (suffix, scheme) in [("dark", ColorScheme.dark), ("light", ColorScheme.light)] {
                let image = try #require(renderMacFrame(app: app, scheme: scheme))
                #expect(image.width == 1440 && image.height == 900)
                if write { try writePNG(image, named: "\(prefix)-\(suffix).png") }
            }
        }
    }
#endif
