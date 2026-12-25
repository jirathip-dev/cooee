// Other ways a file gets into the composer: dropped on the chat, pasted, or a photo just taken.
import CooeeFFI
import SwiftUI
import UniformTypeIdentifiers

/// A picture, document, sound or film from another app.
struct Dropped: Transferable {
    private static let kinds: [UTType] = [
        .image, .compositeContent, .presentation, .spreadsheet, .archive, .audiovisualContent, .commaSeparatedText,
    ]
    let file: Attachment

    /// Whether the owner copied a file. Asking doesn't read it.
    @MainActor static var copied: Bool {
        #if os(iOS)
            UIPasteboard.general.itemProviders.contains { copy in
                kinds.contains { copy.hasItemConformingToTypeIdentifier($0.identifier) }
            }
        #else
            false
        #endif
    }

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .image, importing: take)
        FileRepresentation(importedContentType: .compositeContent, importing: take)
        FileRepresentation(importedContentType: .presentation, importing: take)
        FileRepresentation(importedContentType: .spreadsheet, importing: take)
        FileRepresentation(importedContentType: .archive, importing: take)
        FileRepresentation(importedContentType: .audiovisualContent, importing: take)
        FileRepresentation(importedContentType: .commaSeparatedText, importing: take)
    }

    private static func take(_ received: ReceivedTransferredFile) throws -> Dropped {
        Dropped(file: Attachment(name: received.file.lastPathComponent, data: try Data(contentsOf: received.file)))
    }
}

extension View {
    /// Files dropped here go with the next message.
    func attachesDrops(to chat: ChatModel) -> some View {
        dropDestination(for: Dropped.self) { files, _ in
            guard !files.isEmpty else { return false }
            chat.attach(files.map(\.file))
            return true
        }
    }
}

extension ChatModel {
    func attach(_ files: [Attachment]) {
        attached += files
        feel(.picked)
    }
}

#if os(iOS)
    struct Camera: UIViewControllerRepresentable {
        static var here: Bool { UIImagePickerController.isSourceTypeAvailable(.camera) }

        let taken: (Data?) -> Void

        func makeCoordinator() -> Shutter { Shutter(taken) }

        func makeUIViewController(context: Context) -> UIImagePickerController {
            let camera = UIImagePickerController()
            camera.sourceType = .camera
            camera.delegate = context.coordinator
            return camera
        }

        func updateUIViewController(_ camera: UIImagePickerController, context: Context) {}

        final class Shutter: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
            private let taken: (Data?) -> Void

            init(_ taken: @escaping (Data?) -> Void) { self.taken = taken }

            func imagePickerController(
                _ camera: UIImagePickerController,
                didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
            ) {
                taken((info[.originalImage] as? UIImage)?.jpegData(compressionQuality: 0.85))
            }

            func imagePickerControllerDidCancel(_ camera: UIImagePickerController) { taken(nil) }
        }
    }
#endif
