import SwiftUI

/// The one list of Settings (`docs/design`): on iPhone a box of rows that open a page, on iPad the list at the side.
struct SettingsList: View {
    @Environment(\.look) private var look
    @AppStorage(AppAppearance.key) private var appearance = AppAppearance.system
    let settings: SettingsModel
    let push: PushModel
    /// The page shown beside the list; none on iPhone, where a row opens its page.
    var beside: SettingsSection?
    let open: (SettingsSection) -> Void

    var body: some View {
        if beside == nil {
            VStack(spacing: 0) {
                ForEach(SettingsSection.allCases) { page in
                    if page != SettingsSection.allCases.first {
                        Rectangle().fill(look.palette.edge).frame(height: 1)
                    }
                    row(page)
                }
            }
            .background(look.palette.card, in: .rect(cornerRadius: 16))
        } else {
            VStack(spacing: 0) { ForEach(SettingsSection.allCases, content: row) }
        }
    }

    private func row(_ page: SettingsSection) -> some View {
        let shown = beside == page
        let status = settings.status(of: page, push: push, look: appearance)
        return Button { open(page) } label: {
            HStack(spacing: 11) {
                Image(systemName: page.symbol).font(.system(size: 16)).symbolRenderingMode(.monochrome)
                    .rotationEffect(.degrees(page.turn)).frame(width: 18)
                Text(page.title).ui(15, shown ? .semibold : .medium, look).lineLimit(1).layoutPriority(1)
                Spacer(minLength: 4)
                if let status {
                    Text(status.words).ui(13, .regular, look).lineLimit(1).minimumScaleFactor(0.8)
                        .foregroundStyle(status.waits ? look.palette.amber : look.palette.mute)
                }
                if beside == nil {
                    Image(systemName: "chevron.right").font(.system(size: 13, weight: .medium))
                        .foregroundStyle(look.palette.mute)
                }
            }
            .foregroundStyle(look.palette.foreground)
            .padding(.horizontal, 13).padding(.vertical, 10)
            .frame(minHeight: beside == nil ? 48 : 44)
            .background(shown ? look.palette.card : .clear, in: .rect(cornerRadius: 11))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(shown ? .isSelected : [])
    }
}
