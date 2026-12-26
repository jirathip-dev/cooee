import SwiftUI

/// Settings › Look and sound: the system's look, light or dark, and the app icon.
internal struct LookPage: View {
    @Environment(\.look) private var look
    @AppStorage(AppAppearance.key) private var appearance = AppAppearance.system
    let icon: AppIconModel

    var body: some View {
        SettingsPage {
            PageTitle("Look and sound")
            HStack {
                Text("Look").ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                Spacer()
                choices
            }
            .padding(.horizontal, 13).padding(.vertical, 10)
            .frame(minHeight: 48)
            .background(look.palette.card, in: .rect(cornerRadius: 16))
            VStack(alignment: .leading, spacing: 8) {
                Text("App icon").ui(13, .semibold, look).foregroundStyle(look.palette.mute).padding(.horizontal, 4)
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 84), spacing: 10)], spacing: 10) {
                    ForEach(AppIconChoice.allCases) { choice in
                        let active = icon.choice == choice
                        Button { icon.select(choice) } label: {
                            VStack(spacing: 6) {
                                AppIconPreview(choice: choice, size: 54)
                                    .overlay {
                                        RoundedRectangle(cornerRadius: 13, style: .continuous)
                                            .strokeBorder(active ? look.palette.lead : .clear, lineWidth: 2)
                                    }
                                Text(choice.title).ui(12, active ? .semibold : .regular, look)
                                    .foregroundStyle(active ? look.palette.foreground : look.palette.mute)
                            }
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 8)
                            .background(
                                active ? look.palette.lead.opacity(0.16) : .clear,
                                in: RoundedRectangle(cornerRadius: 12))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(12)
                .background(look.palette.card, in: .rect(cornerRadius: 16))
            }
        }
    }

    private var choices: some View {
        HStack(spacing: 0) {
            ForEach(AppAppearance.allCases, id: \.self) { choice in
                let on = appearance == choice
                Button { appearance = choice } label: {
                    Text(choice.title).ui(13, .medium, look).lineLimit(1).fixedSize()
                        .foregroundStyle(on ? look.palette.foreground : look.palette.mute)
                        .padding(.horizontal, 12).frame(minHeight: 28)
                        .background {
                            if on {
                                RoundedRectangle(cornerRadius: 8).fill(look.palette.background)
                                    .shadow(color: .black.opacity(0.15), radius: 1.5, y: 1)
                            }
                        }
                        .padding(.vertical, 6).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(.horizontal, 2)
        .background { RoundedRectangle(cornerRadius: 10).fill(look.palette.raised).padding(.vertical, 4) }
        .padding(.vertical, -4)
    }
}
