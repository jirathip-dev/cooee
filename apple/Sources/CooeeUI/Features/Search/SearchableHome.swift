import CooeeFFI
import SwiftUI

extension EnvironmentValues {
    @Entry var wideHome = false
}

/// The navigation sidebar can report a compact size class even on a wide iPad.
struct SearchShortcuts: ViewModifier {
    @Bindable var app: AppModel
    let wide: Bool
    let look: Look

    func body(content: Content) -> some View {
        let state = app.search
        let reading = !wide && state.visit != nil
        content
            .environment(\.wideHome, wide)
            .accessibilityHidden(reading)
            .allowsHitTesting(!reading)
            .overlay {
                if !wide, let hit = state.visit {
                    HistoryReader(app: app, hit: hit).id(hit).environment(\.look, look)
                }
            }
            .background {
                if app.isPaired && !look.still {
                    HStack {
                        if wide {
                            Button("Search chats") { state.reveal(focus: true) }.keyboardShortcut("k")
                            if let id = state.visit?.thread ?? app.chat?.id {
                                Button("Find in chat") { state.reveal(in: id, focus: true) }.keyboardShortcut("f")
                            }
                        }
                        if state.visible {
                            Button("Dismiss search") {
                                if state.visit != nil { state.back() } else { state.dismiss() }
                            }.keyboardShortcut(.cancelAction)
                        }
                    }
                    .frame(width: 0, height: 0).clipped().opacity(0).accessibilityHidden(true)
                }
            }
            .onChange(of: app.chat?.id) {
                state.dismiss()
                state.restoreDraft(app.chat)
            }
            .onChange(of: app.sessions.rows.map(\.id)) {
                if let id = state.visit?.thread ?? state.scope, !app.sessions.rows.contains(where: { $0.id == id }) {
                    state.dismiss()
                }
            }
    }
}

struct SearchLauncher: View {
    @Environment(\.look) private var look
    @Environment(\.wideHome) private var wide
    let app: AppModel

    var body: some View {
        if wide {
            Button {
                if app.search.visible { app.search.dismiss() } else { app.search.reveal(focus: true) }
            } label: {
                Image(systemName: "magnifyingglass").font(.system(size: 17, weight: .medium))
                    .foregroundStyle(look.palette.foreground).roundGlass(look, size: 44)
            }
            .help("Search chats (⌘K)").accessibilityLabel("Search chats")
        }
    }
}

struct SearchableHome<Content: View>: View {
    @Environment(\.look) private var look
    @Environment(\.wideHome) private var wide
    @Environment(\.accessibilityReduceMotion) private var reduced
    let app: AppModel
    let opened: (SessionRow) -> Void
    @ViewBuilder let content: () -> Content
    @State private var pull = SearchPull()
    @State private var dragging = false
    @FocusState private var typing: Bool
    private var state: HomeSearch { app.search }

    var body: some View {
        VStack(spacing: 0) {
            if state.visible { field }
            ScrollViewReader { proxy in
                List {
                    Group {
                        Color.clear.frame(height: 0).id("search-top")
                        if state.words.isEmpty { content() } else { SearchResults(app: app, opened: opened) }
                    }
                    .listRowInsets(EdgeInsets()).listRowSeparator(.hidden).listRowBackground(Color.clear)
                }
                .listStyle(.plain).scrollContentBackground(.hidden).environment(\.defaultMinListRowHeight, 0)
                .sensoryFeedback(.selection, trigger: state.visible) { _, shown in shown }
                .scrollBounceBehavior(.always, axes: .vertical)
                .scrollIndicators(.hidden)
                .scrollDismissesKeyboard(.interactively)
                .onScrollPhaseChange { _, phase in
                    dragging = phase == .interacting
                    if !dragging { pull = SearchPull() }
                }
                .onScrollGeometryChange(for: CGFloat.self) { geometry in
                    geometry.contentOffset.y + geometry.contentInsets.top
                } action: { _, offset in adjust(offset) }
                .onChange(of: state.revision) { proxy.scrollTo("search-top", anchor: .top) }
                .onChange(of: state.visible) {
                    if state.visible { proxy.scrollTo("search-top", anchor: .top) } else { typing = false }
                }
                .accessibilityAction(named: "Search chats") { state.reveal(focus: true) }
            }
        }
        .task(id: state.revision) {
            await state.find(using: app.service as? SearchService, offline: app.connection == .offline)
        }
        .onChange(of: app.connection) { if state.visible && state.visit == nil { state.retry() } }
        .onChange(of: state.visit) { if state.visit != nil { typing = false } }
        .onChange(of: state.focusRequest) { typing = true }
    }

    private func adjust(_ offset: CGFloat) {
        guard app.isPaired, !wide,
            let show = pull.update(offset: offset, visible: state.visible, empty: state.words.isEmpty, dragging: dragging)
        else { return }
        withAnimation(reduced ? nil : .easeOut(duration: 0.16)) {
            if show { state.reveal() } else { state.dismiss() }
        }
    }

    private var field: some View {
        let scope = app.sessions.rows.first { $0.id == state.scope }?.title
        let prompt = scope.map { "Find in \($0)" } ?? "Search"
        return HStack(spacing: 9) {
            Image(systemName: "magnifyingglass").foregroundStyle(look.palette.mute)
            TextField(prompt, text: Binding(get: { state.query }, set: state.edit))
                .textFieldStyle(.plain).focused($typing).autocorrectionDisabled()
                .submitLabel(.search).onSubmit { typing = false }
                .accessibilityLabel(prompt)
            if !state.query.isEmpty {
                Button { state.dismiss() } label: {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(look.palette.mute).frame(width: 44, height: 44).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityLabel("Clear search")
            }
        }
        .font(.system(size: 16)).foregroundStyle(look.palette.foreground)
        .padding(.leading, 14).padding(.trailing, state.query.isEmpty ? 14 : 0)
        .frame(minHeight: 44).background(look.palette.card, in: .capsule)
        .padding(.horizontal, 12).padding(.vertical, 8)
        .accessibilityAction(.escape) { state.dismiss() }
        .onAppear { if wide { typing = true } }
    }
}
