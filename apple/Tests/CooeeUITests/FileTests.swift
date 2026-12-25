// Files and pages from a bot: what opens, what a page may do, and how an open page keeps up.
import CooeeFFI
import Foundation
import Testing
import WebKit

@testable import CooeeUI

private func page(_ name: String, _ title: String = "Friday plan") -> ChatFile {
    ChatFile(name: name, title: title, kind: .page, badge: "Page", about: "", saveAs: "\(title).html")
}

@MainActor private func chat(_ service: FakeService, _ files: ChatFile...) -> ChatModel {
    let chat = ChatModel(id: "t1", title: "Trips", persona: Fixtures.planner, service: service)
    for (at, file) in files.enumerated() { chat.apply(.item(item: Fixtures.item(UInt64(at + 1), .file(file: file)))) }
    return chat
}

@MainActor @Test func anOpenPageKeepsUpWithTheOneSentAgain() {
    let chat = chat(FakeService(), page("1-0-a.html"), page("2-0-b.html", "Costs"))
    chat.open(page("1-0-a.html"))
    let opened = chat.opened!
    #expect(chat.current(opened).name == "1-0-a.html")
    #expect(chat.sender(of: opened.file) == "Page from Planner")
    chat.apply(.item(item: Fixtures.item(3, .file(file: page("3-0-c.html")))))
    #expect(chat.current(opened).name == "3-0-c.html")
    chat.open(page("1-0-a.html"))
    #expect(chat.current(chat.opened!).name == "1-0-a.html", "an old version opened on purpose stays")
    #expect(chat.sender(of: ownFile(name: "deck.pdf")) == "File from you")
}

@MainActor @Test func aPageIsSealedAndIsSharedAsTheBotWroteIt() async throws {
    let service = FakeService()
    let words = "<p>hi"
    service.filesByName = ["1-0-a.html": Data(words.utf8)]
    let chat = chat(service, page("1-0-a.html"))
    chat.open(page("1-0-a.html"))
    let opened = chat.opened!
    await opened.load(opened.file, of: chat.id, from: service)
    guard case .page(let html) = opened.shown else { throw CocoaError(.featureUnsupported) }
    #expect(html.contains("default-src 'none'") && html.hasSuffix(words))
    let saved = try #require(opened.saved)
    #expect(saved.lastPathComponent == "Friday plan.html")
    #expect(try String(contentsOf: saved, encoding: .utf8) == words)
    service.filesByName["notes.md"] = Data("<script>".utf8)
    await opened.load(ownFile(name: "notes.md"), of: chat.id, from: service)
    guard case .page(let text) = opened.shown else { throw CocoaError(.featureUnsupported) }
    #expect(text.hasSuffix("&lt;script&gt;"))
}

@Test func onlyATappedLinkLeavesThePageAndOnlyForTheBrowser() {
    let ways: [(String, Bool, PageGuard.Way)] = [
        ("about:blank", false, .stay), ("https://a.example/?secret", false, .nowhere),
        ("https://a.example/", true, .browser), ("mailto:sam@a.example", true, .browser),
        ("file:///etc/passwd", true, .nowhere), ("javascript:alert(1)", true, .nowhere),
        ("cooee://chat/1", true, .nowhere),
    ]
    for (url, tapped, want) in ways { #expect(PageGuard.way(URL(string: url), tapped: tapped) == want, "\(url)") }
}
