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
    @Environment(\.dismiss) private var dismiss
    @State private var item: ItemView?
    @State private var error = ""
    @State private var revealed: [Int: String] = [:]
    /// Each reveal's number, so an older 30-second timer can't hide a newer one.
    @State private var revealCount = 0
    /// The field just copied (-1 for the code), shown as a tick for a moment.
    @State private var copiedIndex: Int?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var oldShown: [Int: String] = [:]
    @State private var historyOpen = false
    @State private var clearingHistory = false
    @State private var code: TotpCode?
    @State private var picking = false
    @State private var saving: (url: URL, name: String)?
    @State private var filing = false
    /// The attached picture being looked at.
    @State private var picture: ShownPicture?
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
            // Each its own button: the star, Edit (or Restore), and ⋯.
            if store.writable, let summary, summary.trashedMs == nil {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        store.setStar(summary, !summary.favorite)
                    } label: {
                        Image(summary.favorite ? "star-fill" : "star")
                            .foregroundStyle(summary.favorite ? Color.bbAccent : Color.bbText)
                            // A small pop when it changes.
                            .keyframeAnimator(initialValue: 1.0, trigger: reduceMotion ? false : summary.favorite) { star, scale in
                                star.scaleEffect(scale)
                            } keyframes: { _ in
                                SpringKeyframe(1.4, duration: 0.12)
                                SpringKeyframe(1.0, duration: 0.35, spring: .bouncy)
                            }
                    }
                    .accessibilityLabel(summary.favorite ? "Remove from favourites" : "Add to favourites")
                }
                ToolbarSpacer(.fixed, placement: .topBarTrailing)
            }
            // In the trash an item is only read or restored, not changed.
            if store.writable, let item, item.trashedMs == nil {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Edit") { store.editing = EditRequest(item: item, type: editType(item.type)) }
                        .tint(Color.bbText)
                }
                ToolbarSpacer(.fixed, placement: .topBarTrailing)
            }
            if store.writable, let summary, summary.trashedMs != nil {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Restore") {
                        Task {
                            await store.mark(summary, "restore")
                            dismiss()
                        }
                    }
                    .tint(Color.bbText)
                }
                ToolbarSpacer(.fixed, placement: .topBarTrailing)
            }
            if let summary {
                ToolbarItem(placement: .topBarTrailing) {
                    Menu { ItemActions(item: summary, openLink: openLink) } label: { Label("More actions", image: "more") }
                }
            }
        }
        .task(id: store.items) { await load() }
        .task(id: totpIndex) {
            guard let index = totpIndex else { return }
            // Made-up codes count down too, to see the last-seconds warning.
            if Preview.isOn {
                while !Task.isCancelled, let c = code {
                    try? await Task.sleep(for: .seconds(1))
                    code = TotpCode(code: c.code, period: c.period, remaining: c.remaining > 1 ? c.remaining - 1 : c.period)
                }
                return
            }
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
        .fullScreenCover(item: $picture) { PictureScreen(picture: $0) }
        .privacySensitive()
    }

    private var totpIndex: Int? { item?.fields.firstIndex { $0.kind == "totp" } }

    private func load() async {
        if Preview.isOn { item = Preview.item(itemId); code = Preview.code; return }
        do { item = try await Api.getItem(vault, itemId) } catch { self.error = errorMessage(error) }
    }

    @ViewBuilder private func header(_ item: ItemView) -> some View {
        Section {
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .top, spacing: 16) {
                    LetterBadge(name: item.title, size: 60, icon: item.type == "login" ? nil : typeIcon(item.type), logo: item.logo)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(item.title).font(.title2.weight(.semibold))
                            .frame(maxWidth: .infinity, alignment: .leading)
                        Text("\(typeNames[item.type] ?? "Item") · \(store.vault?.name ?? "")")
                            .font(.subheadline).foregroundStyle(Color.bbMuted)
                    }
                    .frame(minHeight: 60)
                }
                if !item.tags.isEmpty {
                    FlowLayout(spacing: 6) {
                        ForEach(item.tags, id: \.self) {
                            Text($0).font(.caption.weight(.medium)).foregroundStyle(Color.bbSoft).lineLimit(1)
                                .padding(.horizontal, 10).padding(.vertical, 4)
                                .background(Color.bbPanel2, in: .capsule)
                        }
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
                Text(item.type == "login"
                    ? (overdue ? "This password was due for a change on \(expires)." : "Change this password by \(expires).")
                    : (overdue ? "Ran out on \(expires)." : "Runs out on \(expires)."))
                    .font(.callout).foregroundStyle(overdue ? Color.bbError : Color.bbAccentSoft)
            }
            .listRowBackground((overdue ? Color.bbError : Color.bbAccent).opacity(0.1))
        }
        if let trashed = item.trashedMs {
            Section { Text("In the trash since \(Dates.day(trashed)). It's deleted for good 30 days after that. Restore it to change or use it again.").font(.callout) }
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
                        let ending = (code?.remaining ?? 30) <= 5
                        Circle().trim(from: 0, to: code.map { CGFloat($0.remaining) / CGFloat(max(1, $0.period)) } ?? 1)
                            .stroke(ending ? Color.bbError : Color.bbAccent, style: StrokeStyle(lineWidth: 5, lineCap: .round)).rotationEffect(.degrees(-90))
                            .animation(.linear(duration: 1), value: code?.remaining)
                            .phaseAnimator(ending && !reduceMotion ? [1.0, 0.4] : [1.0]) { ring, opacity in
                                ring.opacity(opacity)
                            } animation: { _ in .easeInOut(duration: 0.5) }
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
                            do {
                                if !Preview.isOn { try await Api.copyText(c.code) }
                                Haptics.done()
                                showCopied(-1)
                                store.notify("Code copied · clears in 30 s")
                            } catch { store.notify(errorMessage(error)) }
                        }
                    } label: { CopyIcon(done: copiedIndex == -1).foregroundStyle(Color.bbAccent) }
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
                            ValueText(text: host(url.element.value ?? ""))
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
                    ValueText(text: pair.element.value ?? "", color: UIColor(Color.bbSoft))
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
            // Tapping the field copies it, the way people copy most.
            Button { copy(f, index) } label: {
                VStack(alignment: .leading, spacing: 3) {
                    Text(label(f)).font(.footnote).foregroundStyle(Color.bbMuted)
                    if !f.concealed {
                        ValueText(text: f.value ?? "")
                    } else if let shown = revealed[index] {
                        ValueText(text: shown, monospaced: true, coloured: true)
                    } else {
                        Text("••••••••••••").foregroundStyle(Color.bbSoft).accessibilityLabel("Hidden")
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Copies it")
            if f.concealed {
                Button {
                    toggle(index)
                } label: { Image(revealed[index] == nil ? "eye" : "eye-off") }
                .buttonStyle(.borderless)
                .foregroundStyle(Color.bbSoft)
                .accessibilityLabel(revealed[index] == nil ? "Show \(label(f))" : "Hide \(label(f))")
            }
            Button { copy(f, index) } label: { CopyIcon(done: copiedIndex == index).foregroundStyle(Color.bbAccent) }
                .buttonStyle(.glass)
                .accessibilityLabel("Copy \(label(f))")
        }
        .padding(.vertical, 4)
    }

    @ViewBuilder private func history(_ item: ItemView) -> some View {
        if !item.history.isEmpty {
            let mayChange = store.writable && item.trashedMs == nil
            Section {
                DisclosureGroup(isExpanded: $historyOpen) {
                    ForEach(Array(item.history.enumerated()), id: \.offset) { n, old in
                        let name = !old.label.isEmpty ? old.label : old.kind == "title" ? "Name" : fieldLabels[old.kind] ?? "Field"
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text("\(name) · until \(Dates.day(old.atMs))").font(.footnote).foregroundStyle(Color.bbMuted)
                                    if old.concealed {
                                        Text(oldShown[n] ?? "••••••••••••").font(oldShown[n] == nil ? .body : .body.monospaced())
                                    } else {
                                        Text(old.value ?? "")
                                    }
                                }
                                Spacer()
                                if old.concealed {
                                    Button {
                                        if oldShown[n] != nil { oldShown[n] = nil } else {
                                            Task { oldShown[n] = try? await Api.revealOldValue(vault, itemId, n) }
                                        }
                                    } label: { Image(oldShown[n] == nil ? "eye" : "eye-off") }
                                    .buttonStyle(.borderless).accessibilityLabel(oldShown[n] == nil ? "Show" : "Hide")
                                }
                                Button {
                                    Task {
                                        do { try await Api.copyOldValue(vault, itemId, n); Haptics.done(); store.notify("Copied · clears in 30 s") }
                                        catch { store.notify(errorMessage(error)) }
                                    }
                                } label: { Image("copy").foregroundStyle(Color.bbAccent) }
                                .buttonStyle(.glass).accessibilityLabel("Copy earlier \(name)")
                            }
                            if mayChange {
                                Button("Put back") { changeHistory("Put back. What it replaced is in the history.") { try await Api.restoreOldValue(vault, itemId, n) } }
                                    .buttonStyle(.borderless).font(.subheadline)
                            }
                        }
                    }
                    if mayChange {
                        Button(clearingHistory ? "Tap again to clear for good" : "Clear history", role: .destructive) {
                            if !clearingHistory { clearingHistory = true; return }
                            clearingHistory = false
                            changeHistory("History cleared") { try await Api.markItem(vault, itemId, "clear_history") }
                        }
                    }
                } label: {
                    Label("History · \(item.history.count) earlier \(item.history.count == 1 ? "value" : "values")", image: "history")
                }
            }
            .listRowBackground(Color.bbPanel)
        }
    }

    private func changeHistory(_ done: String, _ change: @escaping () async throws -> Void) {
        if Preview.isOn { return }
        Task {
            do {
                try await change()
                // Shown values are kept by their place, which moves.
                oldShown = [:]
                revealed = [:]
                await load()
                await store.changed()
                Haptics.done()
                store.notify(done)
            } catch { store.notify(errorMessage(error)) }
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
                        if isPicture(file.name) {
                            Button { viewFile(n) } label: { Image("eye") }
                                .buttonStyle(.glass).disabled(filing).accessibilityLabel("Look at \(file.name)")
                        }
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
        if revealed[index] != nil { withAnimation { revealed[index] = nil }; return }
        revealCount += 1
        let mine = revealCount
        Task {
            do {
                let value = Preview.isOn ? "Qu1et-harbor-v3lvet-7!" : try await Api.revealField(vault, itemId, index)
                withAnimation { revealed[index] = value }
                // Shown passwords fade back to dots after 30 seconds.
                try? await Task.sleep(for: .seconds(30))
                if revealCount == mine { withAnimation(.easeOut(duration: 0.6)) { revealed[index] = nil } }
            } catch { store.notify(errorMessage(error)) }
        }
    }

    private func showCopied(_ index: Int) {
        copiedIndex = index
        Task {
            try? await Task.sleep(for: .seconds(1.2))
            if copiedIndex == index { copiedIndex = nil }
        }
    }

    private func copy(_ f: FieldView, _ index: Int) {
        Task {
            do {
                if !Preview.isOn { try await Api.copyField(vault, itemId, index) }
                Haptics.done()
                showCopied(index)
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

    private func viewFile(_ index: Int) {
        fileTask {
            let found = try await Api.viewAttachment(vault, itemId, index)
            guard let shown = ShownPicture(found) else {
                store.notify("This picture couldn't be shown. Save it to open it in another app.")
                return
            }
            picture = shown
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
