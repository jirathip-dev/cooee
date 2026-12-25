// A file from a chat, opened: its bytes fetched, kept under the name it is shared with, and how to show it.
import CooeeFFI
import Foundation
import Observation

@MainActor @Observable
public final class OpenFile: Identifiable {
    enum Shown: Equatable, Sendable {
        case page(String)
        case document
    }

    nonisolated private static let folder = FileManager.default.temporaryDirectory.appending(path: "cooee-files")

    let file: ChatFile
    /// A page still being worked on: sent again under the same title, the open one changes with it.
    let follows: Bool
    private(set) var shown: Shown?
    /// Where it is kept, to share.
    private(set) var saved: URL?
    private(set) var problem: String?

    init(_ file: ChatFile, follows: Bool) {
        self.file = file
        self.follows = follows
    }

    func load(_ file: ChatFile, of thread: String, from service: ChatService?) async {
        guard let service else { return }
        problem = nil
        do {
            let data = try await service.file(thread: thread, name: file.name)
            let kept = try await Self.keep(data, as: file.saveAs)
            guard !Task.isCancelled else { return }
            saved = kept
            let text = String(decoding: data, as: UTF8.self)
            shown =
                switch file.kind {
                case .page: .page(sealedPage(html: text))
                case .text where file.badge != "CSV": .page(textPage(text: text))
                default: .document
                }
        } catch {
            guard !Task.isCancelled else { return }
            problem = error.localizedDescription
        }
    }

    /// Only the open file stays on the device.
    @concurrent nonisolated private static func keep(_ data: Data, as name: String) async throws -> URL {
        try? FileManager.default.removeItem(at: folder)
        let own = folder.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: own, withIntermediateDirectories: true)
        let url = own.appending(component: name)
        try data.write(to: url, options: [.atomic, .completeFileProtection])
        return url
    }
}

extension ChatModel {
    func open(_ file: ChatFile) {
        opened = OpenFile(file, follows: file.kind == .page && newest(like: file)?.name == file.name)
    }

    /// What `opened` shows now.
    func current(_ opened: OpenFile) -> ChatFile {
        opened.follows ? newest(like: opened.file) ?? opened.file : opened.file
    }

    /// Who `file` came from, under its title.
    func sender(of file: ChatFile) -> String {
        fileFrom(file: file, sender: newest(like: file) == nil ? "you" : persona?.name ?? title)
    }

    private func newest(like file: ChatFile) -> ChatFile? {
        for item in items.reversed() {
            if case .file(let sent) = item.body, sent.title == file.title, sent.kind == file.kind { return sent }
        }
        return nil
    }
}
