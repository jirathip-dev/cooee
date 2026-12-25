// A file or page from the chat, full screen with sharing. It grows out of its card, and a swipe down puts it back.
import CooeeFFI
import SwiftUI

extension EnvironmentValues {
    /// Opens a file; nil while it has not been sent.
    @Entry var openFile: OpenFileAction?
}

struct OpenFileAction {
    let zoom: Namespace.ID
    let open: @MainActor (ChatFile) -> Void
}

extension View {
    /// Files in `chat` open over this view.
    func opensFiles(of chat: ChatModel) -> some View { modifier(FileCover(chat: chat)) }
}

private struct FileCover: ViewModifier {
    @Environment(\.look) private var look
    @Bindable var chat: ChatModel
    @Namespace private var zoom

    func body(content: Content) -> some View {
        let page = content.environment(\.openFile, OpenFileAction(zoom: zoom) { chat.open($0) })
        #if os(iOS)
            page.fullScreenCover(item: $chat.opened) { opened in
                screen(opened).navigationTransition(.zoom(sourceID: opened.file.name, in: zoom))
            }
        #else
            page.sheet(item: $chat.opened) { screen($0) }
        #endif
    }

    private func screen(_ opened: OpenFile) -> some View {
        FileScreen(chat: chat, opened: opened).environment(\.look, look)
    }
}

struct FileScreen: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let chat: ChatModel
    let opened: OpenFile
    @State private var attempt = 0

    private struct Load: Equatable {
        let name: String
        let attempt: Int
    }

    var body: some View {
        let file = chat.current(opened)
        VStack(spacing: 14) {
            head(file)
            box.overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(look.palette.edge, lineWidth: 1) }
                .clipShape(.rect(cornerRadius: 12))
        }
        .padding(.horizontal, 13).padding(.top, 8).padding(.bottom, 10)
        .background(Backdrop())
        .task(id: Load(name: file.name, attempt: attempt)) {
            await opened.load(file, of: chat.id, from: chat.service)
        }
    }

    private func head(_ file: ChatFile) -> some View {
        HStack(spacing: 10) {
            Button { dismiss() } label: { Image(systemName: "xmark").roundGlass(look, size: 44) }
                .accessibilityLabel("Close").keyboardShortcut(.cancelAction)
            VStack(spacing: 1) {
                Text(file.title).ui(16, .semibold, look).foregroundStyle(look.palette.foreground)
                Text(chat.sender(of: file)).ui(13, .regular, look).foregroundStyle(look.palette.mute)
            }
            .lineLimit(1).frame(maxWidth: .infinity)
            .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
            if let saved = opened.saved {
                ShareLink(item: saved) { Image(systemName: "square.and.arrow.up").roundGlass(look, size: 44) }
                    .accessibilityLabel("Share")
            } else {
                Color.clear.frame(width: 44, height: 44)
            }
        }
        .font(.system(size: 17, weight: .medium)).foregroundStyle(look.palette.foreground)
        .buttonStyle(.plain)
        .padding(.horizontal, 4)
    }

    @ViewBuilder private var box: some View {
        Group {
            switch opened.shown {
            case .page(let html): PageView(html: html)
            case .document:
                if let saved = opened.saved, DocumentView.shows(saved) {
                    DocumentView(url: saved)
                } else {
                    note("Cooee can’t show this kind of file. Share it to open it in another app.")
                }
            case nil:
                if let problem = opened.problem {
                    VStack(spacing: 12) {
                        note(problem)
                        Button("Retry") { attempt += 1 }.buttonStyle(.bordered)
                    }
                } else {
                    ProgressView()
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func note(_ text: String) -> some View {
        Text(text).ui(15, .regular, look).foregroundStyle(look.palette.mute)
            .multilineTextAlignment(.center).padding(.horizontal, 24)
    }
}
