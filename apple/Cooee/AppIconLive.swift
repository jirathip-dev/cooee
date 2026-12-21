// Live platform icon switcher for the four 3D bird app icons (Galah, Cockatoo, Budgie, Wren).
import CooeeUI
import SwiftUI

#if os(iOS)
    import UIKit
#else
    import AppKit
#endif

@MainActor
internal enum AppIconLive {
    internal static func apply(_ choice: AppIconChoice) {
        #if os(iOS)
            guard UIApplication.shared.supportsAlternateIcons else { return }
            let target = choice.alternateIconName
            guard UIApplication.shared.alternateIconName != target else { return }
            Task { try? await UIApplication.shared.setAlternateIconName(target) }
        #else
            if choice == .primary {
                NSApplication.shared.applicationIconImage = nil
                return
            }
            guard
                let preview = NSImage(named: choice.previewAssetName),
                let cg = preview.cgImage(forProposedRect: nil, context: nil, hints: nil),
                let grid = AppIconChoice.macGridImage(from: cg, side: 1024)
            else { return }
            NSApplication.shared.applicationIconImage = NSImage(
                cgImage: grid, size: NSSize(width: 512, height: 512))
        #endif
    }
}
