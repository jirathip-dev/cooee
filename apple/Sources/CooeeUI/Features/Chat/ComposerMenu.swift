// The + menu (#254 q1333, q1429): search, then Attach as the top row (Photos, Files; Camera on iPhone), then
// cooee's commands.
import CooeeFFI
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

internal struct ComposerMenu: View {
    @Environment(\.look) private var look
    @Bindable var chat: ChatModel
    let pick: (SlashCommand) -> Void
    let close: () -> Void
    @State private var search = ""
    @State private var files = false
    @State private var camera = false
    @State private var photos: [PhotosPickerItem] = []

    private var shown: [SlashCommand] {
        search.isEmpty ? chat.commands : chat.commands.filter { $0.name.localizedCaseInsensitiveContains(search) }
    }

    var body: some View {
        List {
            Section {
                TextField("Search", text: $search)
            }
            Section("Attach") {
                PhotosPicker(selection: $photos, maxSelectionCount: 10, matching: .images) {
                    Label("Photos", systemImage: "photo.on.rectangle")
                }
                #if os(iOS)
                    if Camera.here {
                        Button { camera = true } label: { Label("Camera", systemImage: "camera") }
                    }
                #endif
                Button { files = true } label: { Label("Files", systemImage: "folder") }
                if Dropped.copied {
                    PasteButton(payloadType: Dropped.self) { pasted in
                        chat.attach(pasted.map(\.file))
                        close()
                    }
                    .labelStyle(.titleAndIcon).buttonBorderShape(.capsule).tint(look.palette.lead)
                }
                Button {
                    close()
                    Task { await chat.startDictation() }
                } label: {
                    Label("Dictate", systemImage: "waveform.and.mic")
                }
                .disabled(chat.call.isCapturing || chat.voiceNote.isCapturing)
                if !chat.isGroup {
                    Button {
                        close()
                        Task { await chat.startCall() }
                    } label: {
                        Label(chat.call.active ? "Back to the call" : "Call", systemImage: "phone")
                    }
                    .disabled(!chat.call.active && (chat.call.starting || chat.isComposerCapturing))
                }
            }
            if chat.turn.effort != nil || chat.turn.policy != nil {
                Section("Session") { SessionChips(turn: chat.turn) }
            }
            Section("Commands") {
                ForEach(shown) { command in
                    Button { pick(command) } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(command.name + (command.argument.map { " " + $0 } ?? ""))
                                .font(.system(size: 16, design: .monospaced))
                            Text(command.detail).ui(14, .regular, look).foregroundStyle(look.palette.mute)
                        }
                    }
                }
            }
        }
        .foregroundStyle(look.palette.foreground)
        .scrollContentBackground(.hidden)
        .background(look.palette.background)
        #if os(iOS)
            .fullScreenCover(isPresented: $camera) {
                Camera { photo in
                    camera = false
                    guard let photo else { return }
                    chat.attach([Attachment(name: "photo.jpg", data: photo)])
                    close()
                }
                .ignoresSafeArea()
            }
        #endif
        .fileImporter(isPresented: $files, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            if case .success(let urls) = result { attach(urls) }
        }
        .onChange(of: photos) { _, picked in
            Task { await attach(picked) }
        }
    }

    private func attach(_ urls: [URL]) {
        for url in urls {
            let open = url.startAccessingSecurityScopedResource()
            defer { if open { url.stopAccessingSecurityScopedResource() } }
            if let data = try? Data(contentsOf: url) {
                chat.attached.append(Attachment(name: url.lastPathComponent, data: data))
            }
        }
        close()
    }

    private func attach(_ picked: [PhotosPickerItem]) async {
        for (index, item) in picked.enumerated() {
            if let data = try? await item.loadTransferable(type: Data.self) {
                chat.attached.append(Attachment(name: "photo-\(index + 1).jpg", data: data))
            }
        }
        close()
    }
}

/// The session's chips over the composer: how hard it thinks and its approval mode.
internal struct SessionChips: View {
    let turn: TurnState
    var body: some View {
        if let effort = turn.effort { LabeledContent("Effort", value: effort) }
        if let policy = turn.policy { LabeledContent("Mode", value: Self.mode(policy)) }
    }

    private static func mode(_ policy: Policy) -> String { policy == .allow ? "Go ahead" : "Ask me first" }
}
