// Settings › Sign-ins (`docs/design`): the Mini's accounts, each with its button, and the card of the sign-in under way.
import CooeeFFI
import SwiftUI

public struct SignInsView: View {
    @Environment(\.look) private var look
    @Environment(\.horizontalSizeClass) private var width
    let model: SignInsModel
    @State private var leaving: SignInRow?

    public init(model: SignInsModel) {
        self.model = model
    }

    public var body: some View {
        StillScroll {
            VStack(alignment: .leading, spacing: 7) {
                if width != .compact {
                    Text("Sign-ins").ui(22, .bold, look).foregroundStyle(look.palette.foreground)
                }
                Text("These accounts live on your Mini.").ui(14, .regular, look).foregroundStyle(look.palette.mute)
                if let problem = model.problem { SignInProblem(text: problem) }
                if !model.rows.isEmpty { list }
                if let card = model.card { SignInCard(model: model, card: card).padding(.top, 6) }
            }
            .padding(.horizontal, 17).padding(.top, 12).padding(.bottom, 24)
            .frame(maxWidth: 640, alignment: .leading).frame(maxWidth: .infinity)
        }
        .background(Backdrop())
        #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            .scrollDismissesKeyboard(.interactively)
        #endif
        .task {
            await model.load()
            await model.check()
        }
    }

    private var list: some View {
        VStack(spacing: 0) {
            ForEach(Array(model.rows.enumerated()), id: \.element.id) { index, row in
                if index > 0 { Rectangle().fill(look.palette.edge).frame(height: 1) }
                line(row)
            }
        }
        .background(look.palette.card, in: .rect(cornerRadius: 16))
    }

    private func line(_ row: SignInRow) -> some View {
        HStack(spacing: 11) {
            VStack(alignment: .leading, spacing: 1) {
                Text(row.name).ui(16, .semibold, look).foregroundStyle(look.palette.foreground)
                Text(row.about).ui(14, .regular, look).foregroundStyle(look.palette.mute)
                if let kept = model.kept, kept.id == row.id { SignInProblem(text: kept.why) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if row.state == .signedOut || row.state == .drifted {
                button("Sign in", strong: true, row) {
                    Task { await model.start(provider: row.provider, account: row.account) }
                }
            } else if row.canSignOut {
                button("Sign out", strong: false, row) { leaving = row }
                    .confirmationDialog(
                        "Sign out of \(row.name)?",
                        isPresented: Binding(get: { leaving?.id == row.id }, set: { if !$0 { leaving = nil } }),
                        titleVisibility: .visible
                    ) {
                        Button("Sign out", role: .destructive) { Task { await model.signOut(row) } }
                        Button("Cancel", role: .cancel) {}
                    } message: {
                        Text(row.signOutSays)
                    }
            }
        }
        .padding(.horizontal, 13).padding(.vertical, 10)
        .frame(minHeight: 60)
        .contentShape(.rect)
        .contextMenu {
            Button("Add another account", systemImage: "plus") {
                Task { await model.start(provider: row.provider, account: nil) }
            }
        }
    }

    private func button(
        _ label: String, strong: Bool, _ row: SignInRow, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Text(label).ui(14, .semibold, look).lineLimit(1).fixedSize()
                .foregroundStyle(strong ? look.palette.background : look.palette.foreground)
                .padding(.horizontal, 13).frame(minHeight: 30)
                .background(strong ? look.palette.foreground : look.palette.raised, in: .capsule)
                .padding(.vertical, 7).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .padding(.vertical, -7)
        .accessibilityLabel("\(label), \(row.name)")
    }
}

/// Why something the owner did here failed.
struct SignInProblem: View {
    @Environment(\.look) private var look
    let text: String

    var body: some View {
        Text(text).ui(14, .regular, look).foregroundStyle(look.palette.red)
            .fixedSize(horizontal: false, vertical: true)
    }
}
