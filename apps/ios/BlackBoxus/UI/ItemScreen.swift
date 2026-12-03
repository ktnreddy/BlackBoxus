import SwiftUI
import UniformTypeIdentifiers

/// One item (`ItemPage.svelte`). Hidden values are fetched only when asked
/// for and hidden again after 30 seconds; copies go through the Rust side,
/// which marks them local-only and expiring.
struct ItemScreen: View {
    let itemId: String
    let openLink: () -> Void
    @EnvironmentObject private var store: VaultStore
    @Environment(\.openURL) private var openURL
    @State private var item: ItemView?
    @State private var error = ""
    @State private var revealed: [Int: String] = [:]
    @State private var oldShown: [Int: String] = [:]
    @State private var historyOpen = false
    @State private var code: TotpCode?
    @State private var picking = false
    @State private var saving: (url: URL, name: String)?
    @State private var filing = false
    @State private var confirmRemove: Int?

    private var vault: String { store.vault?.id ?? "" }
    private var summary: ItemSummary? { store.items.first { $0.id == itemId } }

    var body: some View {
        List {
            if let item {
                header(item)
                states(item)
                fields(item)
                history(item)
                files(item)
                Section {
                    Text("\(Dates.edited(item.modifiedMs)) · Copied passwords clear after 30 seconds")
                        .font(.footnote).foregroundStyle(Color.bbMuted)
                }
                .listRowBackground(Color.clear)
            } else if !error.isEmpty {
                ErrorText(text: error)
            }
        }
        .listStyle(.insetGrouped)
        .listSectionSpacing(.compact)
        .contentMargins(.top, 4, for: .scrollContent)
        .bbScreen()
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if store.writable, let item {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Edit") { store.editing = EditRequest(item: item, type: editType(item.type)) }
                }
            }
            if let summary {
                ToolbarItem(placement: .topBarTrailing) {
                    Menu { ItemActions(item: summary, openLink: openLink) } label: { Label("More actions", image: "more") }
                }
            }
        }
        .task(id: store.items) { await load() }
        .task(id: totpIndex) {
            guard let index = totpIndex, !Preview.isOn else { return }
            while !Task.isCancelled {
                code = try? await Api.totpCode(vault, itemId, index)
                try? await Task.sleep(for: .seconds(1))
            }
        }
        .fileImporter(isPresented: $picking, allowedContentTypes: [.item]) { result in
            guard case .success(let url) = result else { return }
            fileTask {
                let fd = try Files.readDescriptor(url)
                try await Api.addAttachment(vault, itemId, name: url.lastPathComponent, fd: fd)
                await load()
                store.notify("File attached.")
            }
        }
        .fileMover(isPresented: Binding(get: { saving != nil }, set: { if !$0, let s = saving { Files.discard(s.url); saving = nil } }),
                   file: saving?.url) { result in
            if case .success = result { store.notify("File saved.") }
            if let s = saving { Files.discard(s.url) }
            saving = nil
        }
        .privacySensitive()
    }

    private var totpIndex: Int? { item?.fields.firstIndex { $0.kind == "totp" } }

    private func load() async {
        if Preview.isOn { item = Preview.item(itemId); code = Preview.code; return }
        do { item = try await Api.getItem(vault, itemId) } catch { self.error = errorMessage(error) }
    }

    @ViewBuilder private func header(_ item: ItemView) -> some View {
        Section {
            HStack(spacing: 16) {
                LetterBadge(name: item.title, size: 60, icon: item.type == "login" ? nil : typeIcon(item.type), logo: item.logo)
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 6) {
                        if item.favorite { Image("star-fill").sized(18).foregroundStyle(Color.bbAccent).accessibilityLabel("Favourite") }
                        Text(item.title).font(.title2.weight(.semibold))
                    }
                    Text("\(typeNames[item.type] ?? "Item") · \(store.vault?.name ?? "")").font(.subheadline).foregroundStyle(Color.bbMuted)
                    if !item.tags.isEmpty {
                        HStack(spacing: 6) {
                            ForEach(item.tags, id: \.self) {
                                Text($0).font(.caption.weight(.medium)).foregroundStyle(Color.bbSoft)
                                    .padding(.horizontal, 10).padding(.vertical, 4)
                                    .background(Color.bbPanel2, in: .capsule)
                            }
                        }
                        .padding(.top, 2)
                    }
                }
            }
        }
        .listRowBackground(Color.clear)
    }

    @ViewBuilder private func states(_ item: ItemView) -> some View {
        if let expires = item.expires, item.trashedMs == nil {
            let overdue = expires <= Dates.today
            Section {
                Text(overdue ? "This password was due for a change on \(expires)." : "Change this password by \(expires).")
                    .font(.callout).foregroundStyle(overdue ? Color.bbError : Color.bbAccentSoft)
            }
            .listRowBackground((overdue ? Color.bbError : Color.bbAccent).opacity(0.1))
        }
        if let trashed = item.trashedMs {
            Section { Text("In the trash since \(Dates.day(trashed)). It's deleted for good 30 days after that. Restore it from the ⋯ menu.").font(.callout) }
                .listRowBackground(Color.bbAccent.opacity(0.1))
        } else if let archived = item.archivedMs {
            Section { Text("Archived on \(Dates.day(archived)): kept and synced, but not listed or offered for autofill.").font(.callout) }
                .listRowBackground(Color.bbAccent.opacity(0.1))
        }
    }

    @ViewBuilder private func fields(_ item: ItemView) -> some View {
        let indexed = Array(item.fields.enumerated())
        let account = indexed.filter { ["username", "password", "card_number", "cardholder", "card_expiry", "card_code"].contains($0.element.kind) }
        let others = indexed.filter { !["username", "password", "url", "notes", "totp", "card_number", "cardholder", "card_expiry", "card_code"].contains($0.element.kind) }
        if !account.isEmpty {
            Section { ForEach(account, id: \.offset) { fieldRow($0.element, $0.offset) } }.listRowBackground(Color.bbPanel)
        }
        if totpIndex != nil {
            Section {
                HStack(spacing: 16) {
                    ZStack {
                        Circle().stroke(Color.bbLine, lineWidth: 5)
                        Circle().trim(from: 0, to: code.map { CGFloat($0.remaining) / CGFloat(max(1, $0.period)) } ?? 1)
                            .stroke(Color.bbAccent, style: StrokeStyle(lineWidth: 5, lineCap: .round)).rotationEffect(.degrees(-90))
                        Text(code.map { "\($0.remaining)" } ?? "").font(.footnote.weight(.semibold)).monospacedDigit()
                    }
                    .frame(width: 48, height: 48)
                    .accessibilityLabel("\(code?.remaining ?? 0) seconds left")
                    VStack(alignment: .leading, spacing: 2) {
                        Text("One-time code").font(.footnote).foregroundStyle(Color.bbMuted)
                        Text(code.map { String($0.code.prefix(3)) + " " + String($0.code.dropFirst(3)) } ?? "")
                            .font(.system(size: 28, design: .monospaced)).contentTransition(.numericText())
                    }
                    Spacer()
                    Button {
                        guard let c = code else { return }
                        Task {
                            do { try await Api.copyText(c.code); store.notify("Code copied · clears in 30 s") } catch { store.notify(errorMessage(error)) }
                        }
                    } label: { Image("copy") }
                    .buttonStyle(.glass)
                    .accessibilityLabel("Copy one-time code")
                }
            }
            .listRowBackground(Color.bbPanel)
        }
        if let url = indexed.first(where: { $0.element.kind == "url" && !($0.element.value ?? "").isEmpty }) {
            Section {
                Button {
                    Task {
                        if let site = try? await Api.website(vault, itemId), let link = URL(string: site) { openURL(link) }
                    }
                } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Website").font(.footnote).foregroundStyle(Color.bbMuted)
                            Text(host(url.element.value ?? "")).foregroundStyle(Color.bbText)
                        }
                        Spacer()
                        Image("open").foregroundStyle(Color.bbMuted)
                    }
                }
            }
            .listRowBackground(Color.bbPanel)
        }
        ForEach(indexed.filter { $0.element.kind == "notes" && !($0.element.value ?? "").isEmpty }, id: \.offset) { pair in
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text(label(pair.element)).font(.footnote).foregroundStyle(Color.bbMuted)
                    Text(pair.element.value ?? "").textSelection(.enabled).foregroundStyle(Color.bbSoft)
                }
            }
            .listRowBackground(Color.bbPanel)
        }
        if !others.isEmpty {
            Section { ForEach(others, id: \.offset) { fieldRow($0.element, $0.offset) } }.listRowBackground(Color.bbPanel)
        }
    }

    private func fieldRow(_ f: FieldView, _ index: Int) -> some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 3) {
                Text(label(f)).font(.footnote).foregroundStyle(Color.bbMuted)
                if !f.concealed {
                    Text(f.value ?? "").textSelection(.enabled)
                } else if let shown = revealed[index] {
                    Text(shown).font(.body.monospaced()).textSelection(.enabled)
                } else {
                    Text("••••••••••••").foregroundStyle(Color.bbSoft).accessibilityLabel("Hidden")
                }
            }
            Spacer()
            if f.concealed {
                Button {
                    toggle(index)
                } label: { Image(revealed[index] == nil ? "eye" : "eye-off") }
                .buttonStyle(.borderless)
                .foregroundStyle(Color.bbSoft)
                .accessibilityLabel(revealed[index] == nil ? "Show \(label(f))" : "Hide \(label(f))")
            }
            if f.kind == "password" {
                Button { copy(f, index) } label: { Image("copy") }
                    .buttonStyle(.glassProminent)
                    .accessibilityLabel("Copy \(label(f))")
            } else {
                Button { copy(f, index) } label: { Image("copy") }
                    .buttonStyle(.glass)
                    .accessibilityLabel("Copy \(label(f))")
            }
        }
        .padding(.vertical, 4)
    }

    @ViewBuilder private func history(_ item: ItemView) -> some View {
        if !item.passwordHistory.isEmpty {
            Section {
                DisclosureGroup(isExpanded: $historyOpen) {
                    ForEach(Array(item.passwordHistory.enumerated()), id: \.offset) { n, at in
                        HStack {
                            VStack(alignment: .leading, spacing: 3) {
                                Text("Used until \(Dates.day(at))").font(.footnote).foregroundStyle(Color.bbMuted)
                                Text(oldShown[n] ?? "••••••••••••").font(oldShown[n] == nil ? .body : .body.monospaced())
                            }
                            Spacer()
                            Button {
                                if oldShown[n] != nil { oldShown[n] = nil } else {
                                    Task { oldShown[n] = try? await Api.revealOldPassword(vault, itemId, n) }
                                }
                            } label: { Image(oldShown[n] == nil ? "eye" : "eye-off") }
                            .buttonStyle(.borderless).accessibilityLabel(oldShown[n] == nil ? "Show" : "Hide")
                            Button {
                                Task {
                                    do { try await Api.copyOldPassword(vault, itemId, n); store.notify("Old password copied. It clears in 30 seconds.") }
                                    catch { store.notify(errorMessage(error)) }
                                }
                            } label: { Image("copy") }
                            .buttonStyle(.glass).accessibilityLabel("Copy old password")
                        }
                    }
                } label: {
                    Label("Password history · \(item.passwordHistory.count) old", image: "history")
                }
            }
            .listRowBackground(Color.bbPanel)
        }
    }

    @ViewBuilder private func files(_ item: ItemView) -> some View {
        let canFile = store.writable && item.trashedMs == nil
        if !item.attachments.isEmpty || canFile {
            Section {
                ForEach(Array(item.attachments.enumerated()), id: \.offset) { n, file in
                    HStack {
                        VStack(alignment: .leading) {
                            Text(file.name)
                            Text(fileSize(file.size)).font(.footnote).foregroundStyle(Color.bbMuted)
                        }
                        Spacer()
                        Button { saveFile(n, file.name) } label: { Image("save") }
                            .buttonStyle(.glass).disabled(filing).accessibilityLabel("Save \(file.name)")
                        if canFile {
                            Button(confirmRemove == n ? "Tap again" : "Remove", role: .destructive) {
                                if confirmRemove == n { removeFile(n) } else { confirmRemove = n }
                            }
                            .buttonStyle(.borderless).disabled(filing)
                        }
                    }
                }
                if canFile {
                    Button { picking = true } label: { Label(filing ? "Working…" : "Attach a file", image: "paperclip") }
                        .disabled(filing)
                }
            } header: {
                Text("Attached files")
            } footer: {
                if item.attachments.isEmpty { Text("Files up to 5 MB, such as an ID scan. Encrypted like the rest of the item.") }
            }
            .listRowBackground(Color.bbPanel)
        }
    }

    private func toggle(_ index: Int) {
        if revealed[index] != nil { revealed[index] = nil; return }
        Task {
            do {
                revealed[index] = try await Api.revealField(vault, itemId, index)
                try? await Task.sleep(for: .seconds(30))
                revealed[index] = nil
            } catch { store.notify(errorMessage(error)) }
        }
    }

    private func copy(_ f: FieldView, _ index: Int) {
        Task {
            do {
                try await Api.copyField(vault, itemId, index)
                let what = fieldLabels[f.kind] ?? "It"
                store.notify(f.concealed ? "\(what) copied · clears in 30 s" : "\(what) copied")
            } catch { store.notify(errorMessage(error)) }
        }
    }

    private func fileTask(_ task: @escaping () async throws -> Void) {
        guard !filing else { return }
        filing = true
        Task {
            do { try await task() } catch { store.notify(errorMessage(error)) }
            filing = false
        }
    }

    private func saveFile(_ index: Int, _ name: String) {
        fileTask {
            let (url, fd) = try Files.newTemporary(named: name)
            do { try await Api.openAttachment(vault, itemId, index, fd: fd) } catch { Files.discard(url); throw error }
            saving = (url, name)
        }
    }

    private func removeFile(_ index: Int) {
        fileTask {
            try await Api.removeAttachment(vault, itemId, index)
            confirmRemove = nil
            await load()
            store.notify("Attachment removed.")
        }
    }

    private func host(_ url: String) -> String {
        var s = url
        if let r = s.range(of: "://") { s = String(s[r.upperBound...]) }
        return String(s.prefix { $0 != "/" })
    }
}
