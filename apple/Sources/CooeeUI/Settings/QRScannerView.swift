// QR code scanner for pairing links: AVFoundation camera viewfinder on physical iOS devices, with a clean
// paste-link fallback on macOS and the iOS Simulator.
import SwiftUI
#if os(iOS) && !targetEnvironment(simulator)
    @preconcurrency import AVFoundation
#endif

internal struct QRScannerView: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let onScan: (String) -> Void

    @State private var pasted = ""

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Scan pairing QR").ui(17, .semibold, look).foregroundStyle(look.palette.foreground)
                Spacer()
                ActionPill(title: "Close") { dismiss() }
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
            #if os(iOS) && !targetEnvironment(simulator)
                CameraQRPreview { code in
                    onScan(code)
                    dismiss()
                }
                .ignoresSafeArea(edges: .bottom)
            #else
                VStack(spacing: 14) {
                    Image(systemName: "qrcode.viewfinder")
                        .font(.system(size: 48))
                        .foregroundStyle(look.palette.mute)
                    Text("Camera scanning is available on iPhone and iPad. Paste a pairing link here instead.")
                        .ui(14, .regular, look)
                        .foregroundStyle(look.palette.mute)
                        .multilineTextAlignment(.center)
                    TextField("https://mac.local:4747/pair?code=730518", text: $pasted)
                        .textFieldStyle(.plain)
                        .ui(14, .regular, look)
                        .padding(12)
                        .surface(look, radius: 14, interactive: true)
                    ActionPill(title: "Use link", prominent: true, disabled: pasted.trimmingCharacters(in: .whitespaces).isEmpty) {
                        onScan(pasted)
                        dismiss()
                    }
                }
                .padding(24)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            #endif
        }
        .background(Backdrop())
    }
}

#if os(iOS) && !targetEnvironment(simulator)
    private struct CameraQRPreview: UIViewControllerRepresentable {
        let onScan: (String) -> Void

        func makeUIViewController(context: Context) -> QRController {
            QRController(onScan: onScan)
        }

        func updateUIViewController(_ uiViewController: QRController, context: Context) {}
    }

    private final class QRController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
        private let session = AVCaptureSession()
        private let sessionQueue = DispatchQueue(label: "dev.cooee.qr.session", qos: .userInitiated)
        private let onScan: (String) -> Void
        private var preview: AVCaptureVideoPreviewLayer?
        private var scanned = false

        init(onScan: @escaping (String) -> Void) {
            self.onScan = onScan
            super.init(nibName: nil, bundle: nil)
        }

        @available(*, unavailable)
        required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

        override func viewDidLoad() {
            super.viewDidLoad()
            guard let device = AVCaptureDevice.default(for: .video),
                let input = try? AVCaptureDeviceInput(device: device),
                session.canAddInput(input)
            else { return }
            session.addInput(input)
            let output = AVCaptureMetadataOutput()
            guard session.canAddOutput(output) else { return }
            session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: .main)
            output.metadataObjectTypes = [.qr]
            let layer = AVCaptureVideoPreviewLayer(session: session)
            layer.frame = view.bounds
            layer.videoGravity = .resizeAspectFill
            view.layer.addSublayer(layer)
            preview = layer
            sessionQueue.async { [session] in session.startRunning() }
        }

        override func viewDidLayoutSubviews() {
            super.viewDidLayoutSubviews()
            preview?.frame = view.bounds
        }

        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            sessionQueue.async { [session] in
                if session.isRunning { session.stopRunning() }
            }
        }

        nonisolated func metadataOutput(
            _ output: AVCaptureMetadataOutput,
            didOutput metadataObjects: [AVMetadataObject],
            from connection: AVCaptureConnection
        ) {
            guard let readable = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
                let value = readable.stringValue
            else { return }
            Task { @MainActor [weak self] in
                guard let self, !self.scanned else { return }
                self.scanned = true
                self.sessionQueue.async { [session = self.session] in
                    if session.isRunning { session.stopRunning() }
                }
                self.onScan(value)
            }
        }
    }
#endif
