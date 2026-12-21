// iOS Share Extension view controller hosting the pure SwiftUI `ShareSheetView` (zero Blocks, zero TCA).
import CooeeUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers

@objc(ShareViewController)
internal final class ShareViewController: UIViewController {
    private var model: ShareModel?

    internal override func viewDidLoad() {
        super.viewDidLoad()
        Task { @MainActor [weak self] in
            guard let self else { return }
            guard let item = await Self.loadSharedItem(from: self.extensionContext) else {
                self.extensionContext?.cancelRequest(
                    withError: NSError(domain: "com.jirathip.cooee.share", code: 1))
                return
            }
            let shareModel = ShareModel(
                item: item,
                onDone: { [weak self] in
                    self?.extensionContext?.completeRequest(returningItems: nil)
                },
                onCancel: { [weak self] in
                    self?.extensionContext?.cancelRequest(
                        withError: NSError(domain: NSCocoaErrorDomain, code: NSUserCancelledError))
                }
            )
            self.model = shareModel
            self.mount(shareModel)
        }
    }

    private func mount(_ shareModel: ShareModel) {
        let host = UIHostingController(rootView: ShareSheetView(model: shareModel))
        addChild(host)
        view.addSubview(host.view)
        host.view.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            host.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            host.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            host.view.topAnchor.constraint(equalTo: view.topAnchor),
            host.view.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        host.didMove(toParent: self)
    }

    private static func loadSharedItem(from context: NSExtensionContext?) async -> SharedItem? {
        guard let items = context?.inputItems as? [NSExtensionItem] else { return nil }
        for item in items {
            for provider in item.attachments ?? [] {
                if let loaded = await extractItem(from: provider) {
                    return loaded
                }
            }
        }
        return nil
    }

    private static func extractItem(from provider: NSItemProvider) async -> SharedItem? {
        if provider.hasItemConformingToTypeIdentifier(UTType.image.identifier),
            let loaded = await loadObject(provider, type: UTType.image.identifier)
        {
            if let url = loaded as? URL, let data = try? Data(contentsOf: url) {
                let name = url.lastPathComponent.isEmpty ? "photo.jpg" : url.lastPathComponent
                return .file(name: name, bytes: data, photo: true)
            }
            if let image = loaded as? UIImage, let data = image.jpegData(compressionQuality: 0.9) {
                return .file(name: "photo.jpg", bytes: data, photo: true)
            }
            if let data = loaded as? Data {
                return .file(name: "photo.jpg", bytes: data, photo: true)
            }
        }
        if provider.hasItemConformingToTypeIdentifier(UTType.url.identifier),
            let url = await loadObject(provider, type: UTType.url.identifier) as? URL
        {
            if url.isFileURL, let data = try? Data(contentsOf: url) {
                let name = url.lastPathComponent.isEmpty ? "file" : url.lastPathComponent
                let isPhoto = UTType(filenameExtension: url.pathExtension)?.conforms(to: .image) ?? false
                return .file(name: name, bytes: data, photo: isPhoto)
            }
            return .link(url)
        }
        if provider.hasItemConformingToTypeIdentifier(UTType.data.identifier),
            let loaded = await loadObject(provider, type: UTType.data.identifier)
        {
            if let url = loaded as? URL, let data = try? Data(contentsOf: url) {
                let name = url.lastPathComponent.isEmpty ? "file" : url.lastPathComponent
                return .file(name: name, bytes: data, photo: false)
            }
            if let data = loaded as? Data {
                return .file(name: "attachment.bin", bytes: data, photo: false)
            }
        }
        return nil
    }

    private static func loadObject(_ provider: NSItemProvider, type: String) async -> (any NSSecureCoding)? {
        try? await provider.loadItem(forTypeIdentifier: type)
    }
}
