// Regression tests for issue #51: PersonaPanelModel, PairingModel, and RulesModel must keep stable
// ownership across parent SwiftUI re-renders (such as incoming home SSE updates or refreshes) so
// loaded data, edit drafts, errors, and active pairing flows are never reset mid-session.
import CooeeFFI
import Foundation
import SwiftUI
import Testing

#if os(macOS)
    import AppKit
#endif

@testable import CooeeUI

private final class SpyPairingTransport: PairingTransport, @unchecked Sendable {
    var cancelled: [String] = []
    private let lock = NSLock()

    func pair(url: String, code: String, device: String) async throws -> PairResult {
        .paired(token: "tok-spy")
    }

    func pairRequest(url: String, device: String) async throws -> PairAsked {
        PairAsked(word: "maple", claim: "cl-active")
    }

    func pairClaim(url: String, claim: String, device: String) async throws -> ClaimResult {
        .waiting
    }

    func pairCancel(url: String, claim: String, device: String) async throws {
        lock.withLock { cancelled.append(claim) }
    }
}

#if os(macOS)
    @MainActor
    private func renderStillPNG<V: View>(_ view: V, width: CGFloat = 1280, height: CGFloat = 800) -> Data? {
        let renderer = ImageRenderer(content: view.frame(width: width, height: height))
        renderer.scale = 1
        renderer.proposedSize = ProposedViewSize(width: width, height: height)
        guard let image = renderer.cgImage else { return nil }
        return NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
    }
#endif

@MainActor @Test func personaPanelModelPreservesLoadedDataAndDraftAcrossParentRerenders() async throws {
    let service = FixtureService()
    let app = AppModel(service: service)
    await app.refresh()
    let row = try #require(app.sessions.rows.first { $0.id == "t-analyst" })
    app.open(row)
    app.showPanel = true

    #if os(macOS)
        // Drawing a panel starts its load, so the empty one has no server to load from.
        app.panelModels["analyst"] = PersonaPanelModel(personaId: "analyst", threadId: row.id, service: nil)
        let unloadedPNG = try #require(renderStillPNG(RootView(app: app, still: true)))
        app.panelModels["analyst"] = nil
    #endif

    let panel = app.panelModel(for: "analyst", threadId: row.id)
    await panel.load()
    #expect(panel.panel?.persona.name == "Analyst")

    await panel.edit(changed: {}, removed: {})
    let editor = try #require(panel.editor)
    editor.draft.name = "Unsaved Analyst Draft"

    #if os(macOS)
        let hosting = NSHostingView(rootView: RootView(app: app, still: true))
        hosting.frame = NSRect(x: 0, y: 0, width: 1280, height: 800)
        hosting.layoutSubtreeIfNeeded()
        let loadedPNG = try #require(renderStillPNG(RootView(app: app, still: true)))
        // Proves RootView.body actually uses the cached loaded PersonaPanelModel rather than a blank one.
        #expect(loadedPNG != unloadedPNG)
    #endif

    // Simulate incoming home SSE updates and `onChanged` refreshes while the panel/edit sheet is open.
    await app.refresh()
    app.connection = .reconnecting
    app.problem = "transient"

    #if os(macOS)
        hosting.layoutSubtreeIfNeeded()
        let afterRefreshPNG = try #require(renderStillPNG(RootView(app: app, still: true)))
        #expect(afterRefreshPNG != unloadedPNG)
    #endif

    let afterUpdate = app.panelModel(for: "analyst", threadId: row.id)
    #expect(afterUpdate === panel)
    #expect(afterUpdate.panel?.persona.name == "Analyst")
    #expect(afterUpdate.editor === editor && editor.draft.name == "Unsaved Analyst Draft")

    // Saving a draft followed by `onChanged` (`app.refresh()`) preserves the updated panel state.
    #expect(await editor.save())
    await app.refresh()
    #expect(app.panelModel(for: "analyst", threadId: row.id) === panel)
    #expect(panel.panel?.persona.name == "Unsaved Analyst Draft")

    // Switching threads for the same persona keeps the cached model and updates threadId for teach actions.
    let samePersonaOtherThread = app.panelModel(for: "analyst", threadId: "t-analyst-2")
    #expect(samePersonaOtherThread === panel)
    #expect(panel.threadId == "t-analyst-2")

    // Different personas own independent models.
    let chiefPanel = app.panelModel(for: "chief", threadId: "t-chief")
    #expect(chiefPanel !== panel)

    // Unpairing clears cached panel models so old service references are never reused.
    app.unpair()
    #expect(app.panelModel(for: "analyst", threadId: nil) !== panel)
}

@MainActor @Test func pairingModelPreservesActiveFlowAcrossParentRerenders() async throws {
    let service = FixtureService()
    let transport = SpyPairingTransport()
    let app = AppModel(service: service)
    app.pairingTransport = transport
    await app.refresh()

    app.showPairing = true
    let pairing = try #require(app.pairingModel)
    await pairing.requestApproval(url: "https://mac.local:4747")
    #expect(pairing.step == .waiting(url: "https://mac.local:4747", word: "maple", claim: "cl-active"))

    #if os(macOS)
        let hosting = NSHostingView(rootView: RootView(app: app, still: true))
        hosting.frame = NSRect(x: 0, y: 0, width: 1280, height: 800)
        hosting.layoutSubtreeIfNeeded()
        _ = renderStillPNG(RootView(app: app, still: true))
    #endif

    // Parent state changes & re-renders must not recreate PairingModel or reset the waiting step.
    await app.refresh()
    app.connection = .reconnecting
    app.showPairing = true

    #if os(macOS)
        hosting.layoutSubtreeIfNeeded()
        _ = renderStillPNG(RootView(app: app, still: true))
    #endif

    #expect(app.pairingModel === pairing)
    #expect(pairing.step == .waiting(url: "https://mac.local:4747", word: "maple", claim: "cl-active"))
    #expect(transport.cancelled.isEmpty)

    // Dismissing clears the session; reopening starts a fresh PairingModel at step 1.
    app.showPairing = false
    app.clearPairingModel()
    #expect(app.pairingModel == nil)

    app.showPairing = true
    let reopened = try #require(app.pairingModel)
    #expect(reopened !== pairing)
    #expect(reopened.step == .choose)

    app.showPairing = false
    app.clearPairingModel()
}

@MainActor @Test func rulesModelPreservesLoadedRulesAndErrorsAcrossParentRerenders() async throws {
    let service = FixtureService()
    let app = AppModel(service: service)
    await app.refresh()
    let row = try #require(app.sessions.rows.first { $0.id == "t-analyst" })
    app.open(row)
    app.showPanel = true

    let panel = app.panelModel(for: "analyst", threadId: row.id)
    await panel.load()

    let rules = try #require(panel.openRules())
    await rules.load()
    #expect(!rules.rules.isEmpty)
    #expect(rules.agentName == "Codex")
    #expect(await rules.add(effect: .deny, kind: .run, pattern: "   ", folder: nil) == false)
    #expect(rules.addError != nil)
    await rules.setAsksMode(.all)

    #if os(macOS)
        let panelView = PersonaPanelView(
            model: panel,
            onNewChat: { _ in },
            onChanged: {},
            onRemoved: {}
        )
        .environment(\.look, Look(palette: .cooeeDark, still: true))
        let hosting = NSHostingView(rootView: panelView)
        hosting.frame = NSRect(x: 0, y: 0, width: 360, height: 800)
        hosting.layoutSubtreeIfNeeded()
        _ = renderStillPNG(panelView, width: 360, height: 800)
        _ = renderStillPNG(RootView(app: app, still: true))
    #endif

    // Parent updates on AppModel and PersonaPanelModel must not reset the active RulesModel.
    await app.refresh()
    await panel.load()
    app.connection = .reconnecting

    #if os(macOS)
        hosting.layoutSubtreeIfNeeded()
        _ = renderStillPNG(panelView, width: 360, height: 800)
        _ = renderStillPNG(RootView(app: app, still: true))
    #endif

    #expect(panel.rulesModel === rules)
    #expect(!rules.rules.isEmpty)
    #expect(rules.asksMode == .all)
    #expect(rules.addError != nil)

    // Dismissing clears RulesModel; reopening after switching agent gets fresh persona/agent metadata.
    panel.clearRules()
    #expect(panel.rulesModel == nil)

    await panel.edit(changed: {}, removed: {})
    let editor = try #require(panel.editor)
    let claude = try #require(editor.sheet.plans.first { $0.agent == "claude" && $0.usable })
    editor.pick("claude-opus-5-5", on: claude)
    #expect(await editor.save())
    let reopened = try #require(panel.openRules())
    #expect(reopened !== rules)
    #expect(reopened.agentName == "Claude Code")
}
