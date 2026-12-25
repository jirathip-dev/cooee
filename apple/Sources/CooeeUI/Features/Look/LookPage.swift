import SwiftUI

/// Settings › Look: light or dark, and the app icon.
internal struct LookPage: View {
    @Environment(\.look) private var look
    @AppStorage("cooee.appearance") private var appearance = ""
    let icon: AppIconModel

    var body: some View {
        SettingsPage {
            Text("Look").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
            GroupCard("Theme") {
                ForEach(AppAppearance.allCases, id: \.rawValue) { choice in
                    if choice == .dark { Hairline() }
                    Button { appearance = choice.rawValue } label: {
                        HStack {
                            Label(choice == .dark ? "Dark" : "Light", systemImage: choice == .dark ? "moon" : "sun.max")
                            Spacer()
                            if (choice == .dark) == look.palette.dark { Image(systemName: "checkmark") }
                        }
                        .ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                        .padding(14).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits((choice == .dark) == look.palette.dark ? .isSelected : [])
                }
            }
            GroupCard("App Icon") {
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
            }
        }
    }
}
