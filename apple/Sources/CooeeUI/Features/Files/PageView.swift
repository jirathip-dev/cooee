// A bot's page. It runs no script, keeps no cookies and loads nothing from the internet; a tapped link goes to the
// browser.
import CooeeFFI
import SwiftUI
import WebKit

struct PageView: View {
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL
    let html: String
    @State private var page: WebPage?
    @State private var unsafe = false

    var body: some View {
        Group {
            if unsafe {
                Text("Cooee couldn’t block the internet for this page, so it isn’t shown.")
                    .ui(15, .regular, look).foregroundStyle(look.palette.mute)
                    .multilineTextAlignment(.center).padding(24)
            } else if let page {
                WebView(page).webViewBackForwardNavigationGestures(.disabled).webViewLinkPreviews(.disabled)
            } else {
                Color.clear
            }
        }
        .task(id: html) {
            do {
                page = try await PageGuard.page(html) { openURL($0) }
            } catch {
                unsafe = true
            }
        }
    }
}

struct PageGuard: WebPage.NavigationDeciding {
    enum Way { case stay, browser, nowhere }

    private static let offline = """
        [{"trigger":{"url-filter":"^https?:"},"action":{"type":"block"}},
        {"trigger":{"url-filter":"^wss?:"},"action":{"type":"block"}},
        {"trigger":{"url-filter":"^ftp:"},"action":{"type":"block"}}]
        """

    let open: @MainActor (URL) -> Void

    static func way(_ url: URL?, tapped: Bool) -> Way {
        switch url?.scheme?.lowercased() {
        case "about": .stay
        case "https", "http", "mailto": tapped ? .browser : .nowhere
        default: .nowhere
        }
    }

    /// `html` in a web page of its own, once nothing in it can reach the internet.
    @MainActor static func page(_ html: String, open: @escaping @MainActor (URL) -> Void) async throws -> WebPage {
        let store = WKContentRuleListStore.default()
        guard
            let rules = try await store?.compileContentRuleList(
                forIdentifier: "cooee-offline", encodedContentRuleList: offline)
        else { throw CocoaError(.featureUnsupported) }
        var setup = WebPage.Configuration()
        setup.websiteDataStore = .nonPersistent()
        setup.userContentController.add(rules)
        let page = WebPage(configuration: setup, navigationDecider: PageGuard(open: open))
        page.load(html: html)
        return page
    }

    @MainActor func decidePolicy(
        for action: WebPage.NavigationAction, preferences: inout WebPage.NavigationPreferences
    ) async -> WKNavigationActionPolicy {
        preferences.allowsContentJavaScript = false
        let way = Self.way(action.request.url, tapped: action.navigationType == .linkActivated)
        if way == .browser, let url = action.request.url { open(url) }
        return way == .stay ? .allow : .cancel
    }
}
