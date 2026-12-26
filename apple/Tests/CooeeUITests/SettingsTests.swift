// The one list of Settings: its pages, what each row says, and pairing from Devices.
import CooeeFFI
import Foundation
import SwiftUI
import Testing

@testable import CooeeUI

extension FakeService: DeviceService {
    func devices() async throws -> [DeviceInfo] {
        if fails { throw Down() }
        return Fixtures.sampleDevices()
    }
    func renameDevice(id: String, label: String) async throws -> String { label }
    func removeDevice(id: String) async throws {}
    func pairAsks() async throws -> [PairAskInfo] { [] }
    func pairAnswer(id: String, yes: Bool, passkey: Assertion?) async throws {}
    func openPairCode() async throws -> PairCodeInfo {
        pairCodeCalls += 1
        try await pausePairCode?()
        if fails { throw Down() }
        let code = pairCodes.removeFirst()
        openCode = code
        return PairCodeInfo(code: code, link: "https://mini.local/pair?code=\(code)", host: "mini.local")
    }
    func passkeys() async throws -> [PasskeyInfo] { [] }
    func removePasskey(id: String) async throws {}
    func passkeySignin(assertion: Assertion) async throws -> String { "" }
}

@Test func settingsIsOneListInTheOrderOfTheDesign() {
    #expect(SettingsSection.allCases.map(\.title) == ["Sign-ins", "Connectors", "Notifications", "Devices", "Look and sound"])
}

@MainActor @Test func eachRowSaysItsStateAndWhatWaitsOnTheOwner() async throws {
    let app = AppModel(service: FixtureService())
    let settings = app.settings
    func says(_ page: SettingsSection, look: AppAppearance = .system) -> SettingsStatus? {
        settings.status(of: page, push: app.push, look: look)
    }
    for page in SettingsSection.allCases where page != .look { #expect(says(page) == nil, "not known yet") }

    await app.loadSettings()
    #expect(says(.signins) == SettingsStatus(words: "2 signed in"))
    #expect(says(.connectors) == SettingsStatus(words: "1 needs sign-in", waits: true))
    #expect(says(.devices) == SettingsStatus(words: "1 waiting", waits: true))
    #expect(says(.notifications)?.words == "On")
    #expect(AppAppearance.allCases.map { says(.look, look: $0)?.words } == ["System", "Light", "Dark"])

    await settings.devices.declineAsk(try #require(settings.devices.pairAsks.first))
    #expect(says(.devices) == SettingsStatus(words: "2 paired"))
    #expect(SettingsStatus.signIns(2).words == "2 need sign-in")
}

@MainActor @Test func aListWithNothingInItSaysSoOnItsRow() async throws {
    let service = FixtureService()
    let settings = SettingsModel(service: service)
    func says(_ page: SettingsSection) -> String? {
        settings.status(of: page, push: PushModel(service: nil), look: .system)?.words
    }
    service.store.with {
        $0.signins = []
        $0.pairAsks = []
        $0.devices = []
        $0.connectors.connectors.removeAll { $0.name != "github" }
    }
    await settings.loadAll()
    #expect(says(.signins) == "Not signed in")
    #expect(says(.devices) == "None paired")
    #expect(says(.connectors) == "1 needs sign-in")
    #expect(await settings.connectors.remove("github"))
    #expect(says(.connectors) == "None connected", "the last one was removed")
}

@MainActor @Test func aListThatNeverLoadedSaysSoOnItsRow() async throws {
    let nowhere = Server(url: "http://127.0.0.1:1", token: "t")
    let settings = SettingsModel(service: try CooeeClient(server: nowhere, device: "test", retryMs: 1000))
    await settings.loadAll()
    for page in [SettingsSection.signins, .connectors, .devices] {
        #expect(settings.status(of: page, push: PushModel(service: nil), look: .system)?.words == "Couldn’t load")
    }
}

@MainActor @Test func openingAndClosingAddKeepsThatTheConnectorsCouldntLoad() async throws {
    let nowhere = Server(url: "http://127.0.0.1:1", token: "t")
    let settings = SettingsModel(service: try CooeeClient(server: nowhere, device: "test", retryMs: 1000))
    let connectors = settings.connectors
    func says() -> String? { settings.status(of: .connectors, push: PushModel(service: nil), look: .system)?.words }
    await connectors.load()
    let why = try #require(connectors.listProblem)

    connectors.clearProblem()
    #expect(connectors.why("") == nil, "the sheet starts without a reason of its own")
    #expect(says() == "Couldn’t load" && connectors.listProblem == why)

    #expect(await connectors.add("https://mcp.example.com/mcp") == nil)
    #expect(connectors.why("") != nil, "the sheet says why it couldn't add")
    connectors.clearProblem()
    #expect(says() == "Couldn’t load" && connectors.listProblem == why)
}

@MainActor @Test func onlyAnAnswerClearsThatTheConnectorsCouldntLoad() async {
    let model = ConnectorsModel(service: FixtureService())
    await model.add("http://mcp.example.com/mcp")
    #expect(model.problem != nil && model.store.reading.problem == nil, "a refused address isn't a failed load")
    await model.load()
    #expect(model.listProblem == nil && model.store.reading.loaded)
}

@MainActor @Test func aLateAnswerFromBeforeAChangeKeepsThatTheConnectorsCouldntLoad() async {
    let service = FixtureService()
    let settings = SettingsModel(service: service)
    let connectors = settings.connectors
    func says() -> String? {
        settings.status(of: .connectors, push: PushModel(service: nil), look: .system)?.words
    }
    let hook = { hook in service.store.with { $0.connectorsOnTheirWay = hook } }
    await answerLate({ await connectors.load() }, hook: hook) {
        service.store.with { $0.connectorsOnTheirWay = { throw FakeService.Down() } }
        #expect(await connectors.add("https://mcp.example.com/mcp") != nil)
        #expect(says() == "Couldn’t load")
    }
    #expect(says() == "Couldn’t load" && !connectors.store.reading.loaded, "the old answer isn't shown")
    #expect(connectors.listProblem == FakeService.Down().localizedDescription)

    service.store.with { $0.connectorsOnTheirWay = nil }
    await connectors.load()
    #expect(connectors.listProblem == nil && says() == "1 needs sign-in")
}

@MainActor @Test func aListAndItsProblemFollowTheOrderOfTheCallsNotOfTheAnswers() {
    var reading = Reading()
    let (first, second, third) = (reading.ask(), reading.ask(), reading.ask())
    reading.failed(FakeService.Down(), second)
    let showsFirst = reading.answered(first)
    #expect(showsFirst && reading.loaded, "nothing newer is known")
    #expect(reading.problem != nil, "the newer call still failed")
    let showsThird = reading.answered(third)
    #expect(showsThird && reading.problem == nil)
    reading.failed(FakeService.Down(), second)
    let showsSecond = reading.answered(second)
    #expect(!showsSecond && reading.problem == nil, "both are old")

    let old = reading.ask()
    reading.changed()
    reading.failed(FakeService.Down(), old)
    let showsOld = reading.answered(old)
    #expect(!showsOld && reading.problem == nil, "asked for before the change")
    let next = reading.ask()
    let showsNext = reading.answered(next)
    #expect(showsNext)
}

@MainActor @Test func notificationsAreOnOnlyOnceTheServerListsThisDevice() async {
    let service = RecordingSurfaceService()
    let app = AppModel(service: service)
    func says() -> String? { app.settings.status(of: .notifications, push: app.push, look: .system)?.words }
    #expect(says() == nil, "not known yet")

    service.unreachable = true
    await app.loadSettings()
    #expect(says() == "Couldn’t load")

    service.unreachable = false
    service.endpoints = []
    await app.loadSettings()
    #expect(says() == "Off" && !app.push.enabled, "the row and the page agree")

    service.endpoints = ["apns:sandbox:phone"]
    await app.push.register(token: "phone")
    #expect(says() == "On" && app.push.enabled)
    await app.push.unregister()
    #expect(says() == "Off" && !app.push.enabled)
}

@MainActor @Test func aLateLookAtTheEndpointsDoesNotUndoTheRegistrationMadeMeanwhile() async {
    let service = RecordingSurfaceService()
    service.endpoints = []
    let push = PushModel(service: service)
    await answerLate({ await push.refresh() }, hook: { service.endpointsOnTheirWay = $0 }) {
        service.endpoints = ["apns:sandbox:phone"]
        await push.register(token: "phone")
    }
    #expect(push.enabled && push.endpoints == ["apns:sandbox:phone"])
}

@MainActor @Test func anotherCallThatWorksKeepsThatDevicesCouldntLoad() async {
    let mini = FakeService()
    mini.fails = true
    let devices = DevicesModel(service: mini)
    await devices.load()
    let why = FakeService.Down().localizedDescription
    #expect(devices.reading.problem == why && !devices.reading.loaded)
    await devices.registerThisPasskey()
    #expect(devices.problem == nil && devices.reading.problem == why)
    mini.fails = false
    await devices.load()
    #expect(devices.reading.problem == nil && devices.reading.loaded)
}

@MainActor @Test func withoutAServerTheRowsSayNotPairedAndTheOthersKeepTheirState() async {
    let settings = SettingsModel(service: nil)
    let push = PushModel(service: nil)
    func says() -> [String?] {
        SettingsSection.allCases.map { settings.status(of: $0, push: push, look: .dark)?.words }
    }
    #expect(says() == ["Not paired", "Not paired", "Not paired", "Not paired", "Dark"], "before anything loads")
    push.restore(off: true)
    let expected = ["Not paired", "Not paired", "Off", "Not paired", "Dark"]
    await settings.loadAll()
    #expect(says() == expected)
    #expect(!settings.needsAttention)
}

@MainActor @Test func anAccountABotNeedsShowsOnItsRowAndOnHome() async throws {
    let settings = SettingsModel(service: FixtureService())
    await settings.signIns.load()
    #expect(!settings.needsAttention)
    let claude = try #require(settings.signIns.rows.first { $0.provider == "claude" })
    await settings.signIns.signOut(claude)
    #expect(settings.needsAttention)
    let row = settings.status(of: .signins, push: PushModel(service: nil), look: .system)
    #expect(row == SettingsStatus(words: "1 needs sign-in", waits: true))
}

@Test func theLookFollowsTheSystemUntilTheOwnerPicksOne() {
    #expect(AppAppearance(rawValue: "") == .system)
    #expect(AppAppearance.allCases.map(\.scheme) == [nil, .light, .dark])
}

@MainActor @Test func aCodeThatCantBeShownSaysWhyWhereItWasAskedFor() async {
    let mini = FakeService()
    mini.fails = true
    let devices = DevicesModel(service: mini)
    await devices.openPairCode()
    let why = FakeService.Down().localizedDescription
    #expect(devices.codeProblem == why)
    #expect(devices.problem == nil && devices.pairCode == nil)
    await devices.load()
    #expect(devices.codeProblem == why, "loading the page keeps the reason")
    mini.fails = false
    await devices.openPairCode()
    #expect(devices.codeProblem == nil && devices.pairCode?.code == "730518")
    mini.fails = true
    await devices.openPairCode()
    #expect(devices.codeProblem == why && devices.pairCode == nil, "the old code may not work any more")
    #expect(!devices.awaitsCode)
}

@MainActor @Test func aSecondTapWhileACodeIsOnItsWayAsksForNothing() async {
    let mini = FakeService()
    let (arrivals, arrived) = AsyncStream.makeStream(of: Void.self)
    let (releases, release) = AsyncStream.makeStream(of: Void.self)
    mini.pausePairCode = {
        arrived.finish()
        for await _ in releases {}
    }
    let devices = DevicesModel(service: mini)
    let first = Task { await devices.openPairCode() }
    for await _ in arrivals {}
    #expect(devices.awaitsCode)
    await devices.openPairCode()
    #expect(mini.pairCodeCalls == 1)

    release.finish()
    await first.value
    #expect(!devices.awaitsCode && devices.pairCode?.code == "730518")
}

@MainActor @Test func theOldCodeIsGoneWhileItsReplacementIsOnItsWay() async {
    let mini = FakeService()
    let devices = DevicesModel(service: mini)
    await devices.openPairCode()
    #expect(devices.pairCode?.code == "730518")

    let (arrivals, arrived) = AsyncStream.makeStream(of: Void.self)
    let (releases, release) = AsyncStream.makeStream(of: Void.self)
    mini.pausePairCode = {
        arrived.finish()
        for await _ in releases {}
    }
    let next = Task { await devices.openPairCode() }
    for await _ in arrivals {}
    #expect(devices.pairCode == nil && devices.awaitsCode, "the server may have ended the old code already")

    release.finish()
    await next.value
    #expect(devices.pairCode?.code == "164209" && mini.openCode == "164209")
}

@MainActor @Test func aCodeAskedForWhileAnOldRequestIsStuckIsTheOneThatWorks() async {
    let mini = FakeService()
    let (arrivals, arrived) = AsyncStream.makeStream(of: Void.self)
    let (releases, release) = AsyncStream.makeStream(of: Void.self)
    mini.pausePairCode = {
        arrived.finish()
        for await _ in releases {}
    }
    let devices = DevicesModel(service: mini)
    let stuck = Task { await devices.openPairCode() }
    for await _ in arrivals {}
    mini.pausePairCode = nil
    devices.closePairCode()

    let unwanted = Task { await devices.openPairCode() }
    await waitUntil { devices.awaitsCode }
    devices.closePairCode()
    let wanted = Task { await devices.openPairCode() }
    await waitUntil { mini.pairCodeCalls > 1 }
    #expect(mini.pairCodeCalls == 1, "sent before the stuck one ended, it could be served first")
    #expect(devices.awaitsCode && devices.pairCode == nil)

    release.finish()
    for request in [stuck, unwanted, wanted] { await request.value }
    #expect(mini.pairCodeCalls == 2, "one nobody waits for any more is never sent")
    #expect(devices.pairCode?.code == mini.openCode && mini.openCode == "164209")
    #expect(!devices.awaitsCode)
}

@MainActor @Test func aCodeIsGoneOnceTheOwnerLeavesDevicesAndCanBeReplacedBefore() async {
    let mini = FakeService()
    mini.pairCodes = ["730518", "164209", "555123", "901234"]
    let devices = DevicesModel(service: mini)
    await devices.openPairCode()
    #expect(devices.pairCode?.code == "730518")
    await devices.openPairCode()
    #expect(devices.pairCode?.code == "164209", "a used or old code is replaced in place")

    devices.closePairCode()
    await devices.load()
    #expect(devices.pairCode == nil, "opening Devices again offers a new code")

    mini.pausePairCode = { @MainActor in devices.closePairCode() }
    await devices.openPairCode()
    #expect(devices.pairCode == nil, "an answer that comes after leaving isn't kept")
    mini.pausePairCode = nil
    await devices.openPairCode()
    #expect(devices.pairCode?.code == "901234")
}

@MainActor @Test func settingsOpensOnItsListOrOnThePageAskedFor() {
    let app = AppModel(service: FixtureService())
    app.openSettings(.signins)
    #expect(app.showSettings && app.settingsSection == .signins)
    app.openSettings()
    #expect(app.settingsSection == nil)
}
