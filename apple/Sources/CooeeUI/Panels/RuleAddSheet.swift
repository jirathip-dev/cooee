// `Add a rule` sheet (`docs/design/rules`): Answer (Allow / Ask first / Deny), When it wants to (kind),
// kind-specific pattern + hint, In folder / Any space, inline red server error on 400 (no dry-run preview).
import CooeeFFI
import SwiftUI

internal struct RuleAddSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var model: RulesModel

    @State private var effect: RuleEffectKind = .allow
    @State private var kind: Kind = .run
    @State private var pattern = ""
    @State private var limitToFolder = false
    @State private var folder = ""
    @State private var saving = false

    private static let selectableKinds: [Kind] = [.read, .edit, .run, .search, .fetch, .tool]

    var body: some View {
        VStack(spacing: 0) {
            header
            Hairline(inset: 0)
            SettingsPage(maxWidth: 520) {
                effectSection
                kindSection
                patternSection
                folderSection
                if let error = model.addError {
                    Text(error).ui(13, .medium, look).foregroundStyle(look.palette.red)
                }
            }
        }
        .background(Backdrop())
        #if os(macOS)
            .frame(minWidth: 460, minHeight: 480)
        #endif
        .onAppear { model.addError = nil }
    }

    private var saveDisabled: Bool {
        saving
            || pattern.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || (limitToFolder && folder.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
    }

    private var header: some View {
        HStack {
            ActionPill(title: "Cancel") { dismiss() }
            Spacer()
            Text("Add a rule").ui(17, .semibold, look).foregroundStyle(look.palette.foreground)
            Spacer()
            ActionPill(title: "Save", prominent: true, disabled: saveDisabled) { save() }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
    }

    private var effectSection: some View {
        GroupCard("Answer") {
            HStack(spacing: 8) {
                effectButton(.allow, "Allow", look.palette.green)
                effectButton(.ask, "Ask first", look.palette.amber)
                effectButton(.deny, "Deny", look.palette.red)
            }
            .padding(12)
        }
    }

    private func effectButton(_ value: RuleEffectKind, _ title: String, _ color: Color) -> some View {
        let active = effect == value
        return Button { effect = value } label: {
            Text(look.mode == .terminal ? "[\(title.lowercased())]" : title)
                .ui(14, .semibold, look)
                .foregroundStyle(active ? .white : color)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 9)
                .background(
                    active ? color : color.opacity(look.palette.dark ? 0.14 : 0.10),
                    in: RoundedRectangle(cornerRadius: look.radius(12)))
        }
        .buttonStyle(.plain)
    }

    private var kindSection: some View {
        GroupCard("When it wants to") {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 110), spacing: 8)], spacing: 8) {
                ForEach(Self.selectableKinds, id: \.self) { item in
                    let active = kind == item
                    Button { kind = item } label: {
                        HStack(spacing: 6) {
                            Image(systemName: item.symbol).font(.system(size: 13))
                            Text(item.word).ui(14, active ? .semibold : .regular, look)
                        }
                        .foregroundStyle(active ? .white : look.palette.foreground)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 8)
                        .background(
                            active ? look.palette.lead : look.cardFill,
                            in: RoundedRectangle(cornerRadius: look.radius(10)))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(12)
        }
    }

    private var patternSection: some View {
        GroupCard("Matching") {
            VStack(alignment: .leading, spacing: 6) {
                TextField(patternPlaceholder, text: $pattern)
                    .textFieldStyle(.plain)
                    .ui(15, .regular, look)
                    .foregroundStyle(look.palette.foreground)
                    .onSubmit(save)
                Text(patternHint).ui(12, .regular, look).foregroundStyle(look.palette.mute)
            }
            .padding(14)
        }
    }

    private var folderSection: some View {
        GroupCard("Scope") {
            Toggle(isOn: $limitToFolder) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(limitToFolder ? "In folder" : "Any space")
                        .ui(15, .medium, look).foregroundStyle(look.palette.foreground)
                    Text(limitToFolder ? "Only matches inside one folder." : "Applies in every working folder.")
                        .ui(12, .regular, look).foregroundStyle(look.palette.mute)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            if limitToFolder {
                Hairline()
                TextField("~/workspace/project", text: $folder)
                    .textFieldStyle(.plain)
                    .ui(14, .regular, look)
                    .foregroundStyle(look.palette.foreground)
                    .padding(14)
            }
        }
    }

    private var patternPlaceholder: String {
        switch kind {
        case .read: "~/research/**"
        case .edit: "src/**/*.rs"
        case .run: "cargo test*"
        case .search: "sec.gov*"
        case .fetch: "sec.gov/*"
        case .tool: "linear:create_issue"
        case .other: "*"
        }
    }

    private var patternHint: String {
        switch kind {
        case .read, .edit: "File or glob path, e.g. ~/research/** or ~/.ssh/*."
        case .run: "Command prefix or glob, e.g. cargo test* or git push --force*."
        case .search: "Query or domain pattern to match."
        case .fetch: "Host or URL glob, e.g. sec.gov/*."
        case .tool: "Connector and tool name, e.g. linear:*."
        case .other: "Action pattern to match."
        }
    }

    private func save() {
        guard !saving else { return }
        saving = true
        Task {
            let ok = await model.add(
                effect: effect, kind: kind, pattern: pattern, folder: limitToFolder ? folder : nil)
            saving = false
            if ok { dismiss() }
        }
    }
}
