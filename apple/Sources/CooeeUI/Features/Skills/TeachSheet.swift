// The ways to give a bot a skill (`docs/design`, "Connectors": skills use the same kind of list).
import CooeeFFI
import SwiftUI

internal struct TeachSheet: View {
    @Environment(\.look) private var look
    @Environment(\.dismiss) private var dismiss
    let teacher: SkillTeacher
    @State private var linking = false

    var body: some View {
        VStack(spacing: 0) {
            header
            StillScroll {
                VStack(alignment: .leading, spacing: 0) {
                    ways
                    if !linking { SkillProblem(why: teacher.problem) }
                    if !teacher.library.isEmpty {
                        SkillLabel("Library").padding(.top, 18).accessibilityAddTraits(.isHeader)
                        library
                    }
                }
                .padding(.horizontal, 17).padding(.top, 12).padding(.bottom, 24)
                .frame(maxWidth: 640, alignment: .leading).frame(maxWidth: .infinity)
            }
        }
        .background(Backdrop())
        .interactiveDismissDisabled(teacher.doing != nil)
        .sheet(isPresented: $linking, onDismiss: { teacher.problem = nil }) {
            SkillLinkSheet(teacher: teacher).environment(\.look, look)
        }
    }

    private var header: some View {
        ZStack {
            Text("Teach \(teacher.bot) a skill").ui(18, .semibold, look).foregroundStyle(look.palette.foreground)
                .lineLimit(1).padding(.horizontal, 52)
                .accessibilityAddTraits(.isHeader)
            HStack {
                Button { dismiss() } label: {
                    Image(systemName: "chevron.left").font(.system(size: 16, weight: .medium))
                        .foregroundStyle(look.palette.foreground).roundGlass(look, size: 42)
                }
                .buttonStyle(.plain).accessibilityLabel("Back").disabled(teacher.doing != nil)
                Spacer()
            }
        }
        .padding(.horizontal, 17).padding(.top, 16)
    }

    private var ways: some View {
        VStack(spacing: 0) {
            if teacher.hasChat {
                way(
                    "From this chat",
                    teacher.doing == .teach ? "Asking…" : "\(teacher.bot) writes it, and you approve it."
                ) { Task { await teacher.teach() } }
                Hairline(inset: 0)
            }
            way("From a link", "One from skills.sh or GitHub.") {
                teacher.problem = nil
                linking = true
            }
        }
        .background(look.palette.card, in: .rect(cornerRadius: 16))
        .disabled(teacher.doing != nil)
    }

    private func way(_ title: String, _ about: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            SettingRow(symbol: nil, title: title, subtitle: about)
        }
        .buttonStyle(.plain)
    }

    private var library: some View {
        VStack(spacing: 0) {
            ForEach(Array(teacher.library.enumerated()), id: \.element.name) { index, skill in
                if index > 0 { Hairline(inset: 0) }
                HStack(spacing: 0) {
                    SkillWords(skill: skill)
                    add(skill).padding(.trailing, 14)
                }
            }
        }
        .background(look.palette.card, in: .rect(cornerRadius: 16))
        .disabled(teacher.doing != nil)
    }

    private func add(_ skill: SkillItem) -> some View {
        Button { Task { await teacher.add(skill) } } label: {
            Text(teacher.doing == .library(skill.name) ? "Adding…" : "Add")
                .ui(13, .semibold, look).foregroundStyle(look.palette.foreground)
                .padding(.horizontal, 13).frame(height: 30)
                .background(look.palette.raised, in: .rect(cornerRadius: 15))
                .frame(minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Add \(skillTitle(name: skill.name))")
    }
}
