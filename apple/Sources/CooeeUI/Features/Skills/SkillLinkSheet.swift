// A skill from a link: the link, then the skill it leads to. Nothing is saved before Add.
import CooeeFFI
import SwiftUI

internal struct SkillLinkSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    @Bindable var teacher: SkillTeacher
    @FocusState private var typing: Bool

    var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 0) {
                if let shown = teacher.shown { preview(shown) } else { ask }
            }
            .padding(.horizontal, 20).padding(.vertical, 16)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        .interactiveDismissDisabled(teacher.doing != nil)
        .onDisappear { teacher.shown = nil }
    }

    @ViewBuilder private var ask: some View {
        SkillHeader(title: "From a link", busy: teacher.doing != nil) { dismiss() }
        StillField(placeholder: "https://skills.sh/…", text: $teacher.link, fontSize: 16) {
            Task { await teacher.read() }
        }
        .focused($typing)
        .autocorrectionDisabled()
        #if os(iOS)
            .keyboardType(.URL)
            .textInputAutocapitalization(.never)
        #endif
        .skillBox(look)
        .accessibilityLabel("Link")
        .disabled(teacher.doing != nil)
        .padding(.top, 12)
        .onAppear { typing = true }
        Text("You see the skill before it is added.").ui(13, .regular, look).foregroundStyle(look.palette.mute)
            .padding(.horizontal, 4).padding(.top, 9)
        SkillProblem(why: teacher.problem)
        buttons(teacher.doing == .read ? "Reading…" : "Show", ready: teacher.canRead, cancel: { dismiss() }) {
            await teacher.read()
        }
    }

    @ViewBuilder private func preview(_ shown: LinkedSkill) -> some View {
        SkillHeader(title: skillTitle(name: shown.skill.name), busy: teacher.doing != nil) { dismiss() }
        Text(shown.skill.description).ui(14, .regular, look).foregroundStyle(look.palette.mute).padding(.horizontal, 4)
        SkillLabel("What it says").padding(.top, 14)
        Text(shown.skill.body).ui(16, .regular, look).foregroundStyle(look.palette.foreground)
            .textSelection(.enabled).skillBox(look)
        if let source = URL(string: shown.source) {
            Link("Open its page", destination: source).ui(13, .regular, look).foregroundStyle(look.palette.lead)
                .padding(.horizontal, 4).padding(.top, 9)
        }
        SkillProblem(why: teacher.problem)
        buttons(teacher.doing == .add ? "Adding…" : "Add", ready: teacher.doing == nil, cancel: back) {
            await teacher.addShown()
        }
    }

    private func back() {
        teacher.problem = nil
        teacher.shown = nil
    }

    private func buttons(
        _ label: String, ready: Bool, cancel: @escaping () -> Void, go: @escaping () async -> Void
    ) -> some View {
        HStack(spacing: 10) {
            Spacer()
            CardButton(label: "Cancel", action: cancel).disabled(teacher.doing != nil)
            CardButton(label: label, strong: true) { Task { await go() } }
                .disabled(!ready)
        }
        .padding(.top, 18)
    }
}
