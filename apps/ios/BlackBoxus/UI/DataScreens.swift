import SwiftUI
import UniformTypeIdentifiers

/// Settings › Import passwords.
struct ImportScreen: View {
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var step = "choose"
    @State private var picking = false
    @State private var exportPassword = ""
    @State private var ownExport = false
    @State private var keepass = false
    @State private var fileName = ""
    @State private var preview: ImportPreview?
    @State private var target = ""
    @State private var progress: ImportProgress?
    @State private var duplicates = 0
    @State private var busy = false
    @State private var error = ""

    private var writable: [VaultSummary] { store.vaults.filter(\.writable) }
    private var total: Int { preview.map { max(0, $0.logins + $0.notes + $0.others - duplicates) } ?? 0 }

    var body: some View {
        Form {
            Text("Pick an export from your old password manager or browser, a KeePass database, or a BlackBoxus export (.blackboxus) you made earlier.")
                .foregroundStyle(Color.bbSoft).listRowBackground(Color.clear)
            if step == "password" {
                Section {
                    Text(keepass ? "\(fileName) is a KeePass database. Type its master password. It opens here and isn't saved."
                                 : "\(fileName) is a BlackBoxus export. Type the export password chosen when it was made.")
                    SecretField(title: keepass ? "KeePass master password" : "Export password", text: $exportPassword)
                    Button(busy ? "Opening… (a few seconds)" : keepass ? "Open the database" : "Open the export") {
                        busy = true
                        error = ""
                        Task {
                            do { preview = try await Api.importOpenExport(exportPassword); exportPassword = ""; step = "preview" }
                            catch { self.error = errorMessage(error) }
                            busy = false
                        }
                    }
                    .disabled(busy || exportPassword.isEmpty)
                }
                .listRowBackground(Color.bbPanel)
            }
            if step == "choose" || step == "preview" {
                Section {
                    Button { picking = true } label: {
                        Label {
                            VStack(alignment: .leading) {
                                Text(step == "preview" ? fileName : "Choose a file").foregroundStyle(Color.bbText)
                                Text(step == "preview" ? "\(preview?.source ?? "") format · tap to change" : "Bitwarden, 1Password, KeePass, Chrome, Firefox, LastPass and more")
                                    .font(.footnote).foregroundStyle(Color.bbMuted)
                            }
                        } icon: { Image(systemName: "doc") }
                    }
                    .disabled(busy)
                }
                .listRowBackground(Color.bbPanel)
            }
            if step == "preview", let p = preview {
                Section {
                    LabeledContent("Logins found", value: "\(p.logins)")
                    if p.notes > 0 { LabeledContent("Notes found", value: "\(p.notes)") }
                    if p.others > 0 { LabeledContent("Cards and other items", value: "\(p.others)") }
                    if p.folders > 0 { LabeledContent("Folders, kept as tags", value: "\(p.folders)") }
                    if duplicates > 0 { LabeledContent("Already in your vault", value: "\(duplicates) skipped") }
                    if p.skipped > 0 { LabeledContent("Left out (empty or deleted)", value: "\(p.skipped)") }
                    Picker("Put them in", selection: $target) { ForEach(writable) { Text($0.name).tag($0.id) } }
                } footer: {
                    if !ownExport { Text("This file holds your passwords in plain text. Delete it from Files once the import finishes.") }
                }
                .listRowBackground(Color.bbPanel)
                Button("Import \(total) \(total == 1 ? "item" : "items")", action: start)
                    .buttonStyle(.glassProminent).disabled(busy || target.isEmpty || total == 0)
                    .frame(maxWidth: .infinity).listRowBackground(Color.clear)
            }
            if step == "running" || step == "done" {
                Section {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("\(step == "done" ? "Finished" : "Importing…") \(progress?.done ?? 0) of \(progress?.total ?? total)")
                        ProgressView(value: Double(progress?.done ?? 0), total: Double(max(1, progress?.total ?? total)))
                        if let wait = progress?.waitingSeconds { Text("The server asked us to slow down. Carrying on in \(wait)s.").font(.footnote) }
                    }
                    if let e = progress?.error { ErrorText(text: e) }
                    if step == "done" && !ownExport {
                        Label("Now delete \(fileName) in the Files app. It still holds your passwords in plain text.", systemImage: "exclamationmark.triangle")
                            .foregroundStyle(Color.bbAccentSoft)
                    }
                }
                .listRowBackground(Color.bbPanel)
                if step == "done" {
                    Button("Done") { Task { await Api.importFinish(); onDone() } }
                        .buttonStyle(.glassProminent).frame(maxWidth: .infinity).listRowBackground(Color.clear)
                }
            }
            ErrorText(text: error).listRowBackground(Color.clear)
        }
        .bbScreen()
        .navigationTitle("Import passwords")
        .fileImporter(isPresented: $picking, allowedContentTypes: [.item]) { result in
            guard case .success(let url) = result else { return }
            busy = true
            error = ""
            Task {
                do {
                    let fd = try Files.readDescriptor(url)
                    let chosen = try await Api.importChosen(name: url.lastPathComponent, fd: fd)
                    fileName = chosen.fileName
                    preview = chosen.preview
                    ownExport = chosen.needsPassword
                    keepass = chosen.passwordFor == "keepass"
                    step = chosen.needsPassword ? "password" : "preview"
                } catch { self.error = errorMessage(error) }
                busy = false
            }
        }
        .task(id: "\(target)\(step)") {
            if target.isEmpty { target = writable.first?.id ?? "" }
            duplicates = 0
            if step == "preview", !target.isEmpty { duplicates = (try? await Api.importDuplicates(target)) ?? 0 }
        }
        .onDisappear {
            // Forget the chosen file when leaving before importing.
            if step != "running" { Task { await Api.importFinish() } }
        }
    }

    private func start() {
        busy = true
        error = ""
        Task {
            do {
                try await Api.importStart(target)
                step = "running"
                while true {
                    let now = try await Api.importProgress()
                    progress = now
                    if !now.running { break }
                    try await Task.sleep(for: .milliseconds(500))
                }
                step = "done"
                await store.changed()
                if progress?.error == nil { store.notify("Imported \(progress?.done ?? 0) items.") }
            } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

/// Settings › Export your vaults: encrypted (the default) or a plain CSV.
/// Written by Rust into a new file, then moved where the person chooses,
/// so no copy stays behind.
struct ExportScreen: View {
    let email: String
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var format = "encrypted"
    @State private var master = ""
    @State private var password = ""
    @State private var confirm = ""
    @State private var ok = false
    @State private var understood = false
    @State private var busy = false
    @State private var error = ""
    @State private var made: URL?
    @State private var done: ExportDone?

    private var encrypted: Bool { format == "encrypted" }
    private var ready: Bool { !master.isEmpty && (encrypted ? ok : understood) }

    var body: some View {
        FormPage(title: "Export your vaults",
                 lede: "A copy of every vault you can open, in one file: a backup to keep, or a way to move to another account or app.",
                 button: busy ? "Preparing the file…" : "Choose where to save it", busy: busy, enabled: ready, action: export) {
            Section {
                Picker("Format", selection: $format) {
                    Text("Encrypted (.blackboxus) · recommended").tag("encrypted")
                    Text("Plain CSV").tag("csv")
                }
                .pickerStyle(.inline)
                .labelsHidden()
            } footer: {
                Text(encrypted ? "Locked with an export password you choose now. Only BlackBoxus can open it."
                               : "For moving to another password manager. Not encrypted.")
            }
            .listRowBackground(Color.bbPanel)
            Section { SecretField(title: "Your master password, to confirm it's you", text: $master) }.listRowBackground(Color.bbPanel)
            if encrypted {
                Section {
                    NewPasswordFields(email: email, label: "Export password", password: $password, confirm: $confirm, ok: $ok)
                } footer: {
                    Text("Use a different password from your master password. Without it the file can't be opened, by anyone.")
                }
                .listRowBackground(Color.clear)
            } else {
                Section {
                    Label("Anyone who gets the CSV can read every password in it. Import it right away, then delete it.", systemImage: "exclamationmark.triangle")
                        .foregroundStyle(Color.bbAccentSoft)
                    Toggle("I understand this file isn't encrypted", isOn: $understood)
                }
                .listRowBackground(Color.bbPanel)
            }
            ErrorText(text: error).listRowBackground(Color.clear)
        }
        .fileMover(isPresented: Binding(get: { made != nil }, set: { if !$0, let url = made { Files.discard(url); made = nil } }), file: made) { result in
            if let url = made { Files.discard(url) }
            made = nil
            if case .success = result, let d = done {
                let left = d.leftOut > 0 ? " \(d.leftOut) left out: they need a newer app." : ""
                store.notify("Exported \(d.items) items from \(d.vaults) \(d.vaults == 1 ? "vault" : "vaults").\(left)")
                onDone()
            }
        }
    }

    private func export() {
        busy = true
        error = ""
        let day = Dates.today
        let name = encrypted ? "BlackBoxus export \(day).blackboxus" : "BlackBoxus export \(day) UNENCRYPTED.csv"
        Task {
            do {
                let (url, fd) = try Files.newTemporary(named: name)
                do {
                    done = try await Api.exportFile(fd: fd, format: format, master: master,
                                                    password: encrypted ? password : nil, confirm: encrypted ? confirm : nil, day: day)
                } catch { Files.discard(url); throw error }
                master = ""; password = ""; confirm = ""
                made = url
            } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

/// Items changed both on this \(Device.name) while offline and somewhere else, one
/// at a time (`ConflictPage.svelte`).
struct ConflictsScreen: View {
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var list: [ConflictView] = []
    @State private var keepMine = true
    @State private var busy = false
    @State private var error = ""
    @State private var shown: [String: String] = [:]

    var body: some View {
        let current = list.first
        Form {
            Text("You edited it on this \(Device.name) while offline, and it was also changed on another device. Pick the one to keep, or keep both.")
                .foregroundStyle(Color.bbSoft).listRowBackground(Color.clear)
            ErrorText(text: error).listRowBackground(Color.clear)
            if let c = current {
                ForEach([true, false], id: \.self) { mine in
                    let v = mine ? c.mine : c.theirs
                    Section {
                        Button { keepMine = mine } label: {
                            HStack {
                                Image(systemName: keepMine == mine ? "largecircle.fill.circle" : "circle").foregroundStyle(Color.bbAccent)
                                VStack(alignment: .leading) {
                                    Text(mine ? "This \(Device.name)" : "Another device").foregroundStyle(Color.bbText)
                                    Text((mine ? "Edited offline" : "Edited") + (v.changedMs > 0 ? " · \(Dates.dayTime(v.changedMs))" : ""))
                                        .font(.footnote).foregroundStyle(Color.bbMuted)
                                }
                            }
                        }
                        if v.deleted {
                            Text("Deleted")
                        } else {
                            ForEach(v.fields, id: \.index) { f in
                                let key = "\(mine):\(f.index)"
                                LabeledContent(f.label.isEmpty ? fieldLabels[f.kind] ?? "Field" : f.label) {
                                    if f.concealed {
                                        Button(shown[key] ?? "Show") {
                                            if shown[key] != nil { shown[key] = nil } else {
                                                Task { shown[key] = try? await Api.conflictField(c.vault, c.item, mine: mine, index: f.index) }
                                            }
                                        }
                                        .font(shown[key] == nil ? .body : .body.monospaced())
                                    } else {
                                        Text(f.value ?? "")
                                    }
                                }
                            }
                        }
                    }
                    .listRowBackground(keepMine == mine ? Color.bbAccent.opacity(0.1) : Color.bbPanel)
                }
                Button(keepMine ? "Keep this \(Device.name)'s version" : "Keep the other version") { keep(keepMine ? "mine" : "theirs") }
                    .buttonStyle(.glassProminent).frame(maxWidth: .infinity).disabled(busy).listRowBackground(Color.clear)
                if !c.mine.deleted {
                    Button("Keep both as separate items") { keep("both") }.frame(maxWidth: .infinity).disabled(busy).listRowBackground(Color.clear)
                }
            }
        }
        .bbScreen()
        .navigationTitle(current.map { "\($0.title) was changed in two places" } ?? "Changed in two places")
        .navigationBarTitleDisplayMode(.inline)
        .task {
            do { list = try await Api.pendingChanges().conflicts } catch { self.error = errorMessage(error) }
        }
    }

    private func keep(_ choice: String) {
        guard let c = list.first, !busy else { return }
        busy = true
        error = ""
        Task {
            do {
                try await Api.resolveConflict(c.vault, c.item, keep: choice)
                list.removeFirst()
                keepMine = true
                shown = [:]
                store.notify(choice == "both" ? "Kept both as separate items." : "Saved and synced.")
                store.conflicts = list.count
                await store.refreshItems()
                if list.isEmpty { onDone() }
            } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}
