// A PDF, image, document or sheet, drawn by Quick Look.
import SwiftUI

#if os(iOS)
    import QuickLook

    struct DocumentView: UIViewControllerRepresentable {
        let url: URL

        static func shows(_ url: URL) -> Bool { QLPreviewController.canPreview(url as NSURL) }

        func makeCoordinator() -> Source { Source(url) }

        func makeUIViewController(context: Context) -> QLPreviewController {
            let preview = QLPreviewController()
            preview.dataSource = context.coordinator
            return preview
        }

        func updateUIViewController(_ preview: QLPreviewController, context: Context) {
            guard context.coordinator.url != url else { return }
            context.coordinator.url = url
            preview.reloadData()
        }

        final class Source: NSObject, QLPreviewControllerDataSource {
            var url: URL

            init(_ url: URL) { self.url = url }

            func numberOfPreviewItems(in controller: QLPreviewController) -> Int { 1 }

            func previewController(_ controller: QLPreviewController, previewItemAt index: Int) -> QLPreviewItem {
                url as NSURL
            }
        }
    }
#else
    struct DocumentView: View {
        let url: URL

        static func shows(_ url: URL) -> Bool { false }

        var body: some View { EmptyView() }
    }
#endif
