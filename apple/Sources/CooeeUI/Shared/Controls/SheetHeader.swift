import SwiftUI

/// A sheet's title, with a way back and maybe one to add.
internal struct SheetHeader: View {
    @Environment(\.look) private var look
    let title: String
    let back: () -> Void
    var add: (() -> Void)?
    var addLabel = "Add"

    var body: some View {
        ZStack {
            Text(title).ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
                .lineLimit(1).padding(.horizontal, 54)
                .accessibilityAddTraits(.isHeader)
            HStack {
                round("chevron.left", "Back", action: back)
                Spacer()
                if let add { round("plus", addLabel, action: add) }
            }
        }
        .padding(.horizontal, 17).padding(.top, 16)
    }

    private func round(_ symbol: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 16, weight: .medium))
                .foregroundStyle(look.palette.foreground).roundGlass(look, size: 42)
        }
        .buttonStyle(.plain).accessibilityLabel(label)
    }
}
