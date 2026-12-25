import SwiftUI
import VisionKit

private struct Spec: Hashable {
    var kind: String
    var label: String
    var concealed = false
    var multiline = false
    var placeholder = ""
    var keyboard: UIKeyboardType = .default
    var optional = false
}

private let forms: [String: [Spec]] = [
    "login": [
        Spec(kind: "username", label: "Username or email", keyboard: .emailAddress),
        Spec(kind: "password", label: "Password", concealed: true),
        Spec(kind: "url", label: "Website", keyboard: .URL),
        Spec(kind: "totp", label: "One-time code secret", concealed: true, placeholder: "Setup key or otpauth:// link", optional: true),
        Spec(kind: "notes", label: "Notes", multiline: true, optional: true),
    ],
    "note": [Spec(kind: "notes", label: "Note", multiline: true)],
    "card": [
        Spec(kind: "cardholder", label: "Name on card"),
        Spec(kind: "card_number", label: "Card number", concealed: true, keyboard: .numberPad),
        Spec(kind: "card_expiry", label: "Expiry date", placeholder: "MM/YY", keyboard: .numbersAndPunctuation),
        Spec(kind: "card_code", label: "Security code", concealed: true, keyboard: .numberPad),
        Spec(kind: "notes", label: "Notes", multiline: true, optional: true),
    ],
]

private let names = ["login": "login", "card": "card", "note": "secure note"]

/// A field the form has no row of its own for.
private struct Extra: Identifiable {
    let id = UUID()
    var kind: String
    var label: String
    var value: String
    var custom: Bool { kind == "text" || kind == "concealed" }
    /// Has a value but no name to find it by.
    var unnamed: Bool { custom && label.trimmingCharacters(in: .whitespaces).isEmpty && !value.isEmpty }
    /// Where the keyboard is, for its name and its value.
    var nameKey: String { "name-\(id)" }
    var valueKey: String { "value-\(id)" }
}

/// A new item or changes to one (`EditItem.svelte`), as a sheet. Hidden
/// values are fetched to fill the form and leave with it.
struct EditItemScreen: View {
    let vault: VaultSummary
    let existing: ItemView?
    let onSaved: (_ id: String, _ vault: String, _ wasNew: Bool) -> Void
    @EnvironmentObject private var store: VaultStore
    @Environment(\.dismiss) private var dismiss
    @State private var kind: String
    @State private var target: String
    @State private var title: String
    @State private var tagText: String
    @State private var expires: Date?
    /// The website and the password last made to fit its rules.
    @State private var fitted: String?
    @State private var values: [String: String] = [:]
    @State private var extra: [Extra] = []
    @State private var added: Set<String> = []
    /// Saving was tried while a custom field had no name.
    @State private var askNames = false
    @State private var busy = false
    @State private var loading: Bool
    @State private var error = ""
    @State private var rating: Rating?
    @State private var scanning = false

    init(vault: VaultSummary, existing: ItemView?, type: String, onSaved: @escaping (String, String, Bool) -> Void) {
        self.vault = vault
        self.existing = existing
        self.onSaved = onSaved
        _kind = State(initialValue: forms[type] == nil ? "login" : type)
        _target = State(initialValue: vault.id)
        _title = State(initialValue: existing?.title ?? "")
        _tagText = State(initialValue: existing?.tags.joined(separator: ", ") ?? "")
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd"
        _expires = State(initialValue: existing?.expires.flatMap { f.date(from: $0) })
        _loading = State(initialValue: existing != nil)
    }

    /// The field being typed in, for the keyboard's Next key.
    @FocusState private var focused: String?
    /// The order Next moves through: the name, then the one-line fields shown.
    private var order: [String] { ["name"] + specs.filter { visible($0) && !$0.multiline }.map(\.kind) }

    /// Next moves to the following field; Done on the last one saves.
    private func next(after key: String) {
        guard let i = order.firstIndex(of: key) else { return }
        if i + 1 < order.count {
            focused = order[i + 1]
        } else if !title.trimmingCharacters(in: .whitespaces).isEmpty && !busy {
            save()
        }
    }

    private func submitLabel(_ key: String) -> SubmitLabel { order.last == key ? .done : .next }

    private var specs: [Spec] { forms[kind] ?? [] }
    private func visible(_ s: Spec) -> Bool { !s.optional || added.contains(s.kind) || !(values[s.kind] ?? "").isEmpty }
    private var enabled: Bool { !busy && !loading }

    var body: some View {
        NavigationStack {
            Form {
                if existing == nil {
                    Picker("Type", selection: $kind) {
                        Text("Login").tag("login")
                        Text("Card").tag("card")
                        Text("Secure note").tag("note")
                    }
                    .pickerStyle(.segmented)
                    .listRowBackground(Color.clear)
                }
                Section {
                    Captioned("Name") {
                        TextField("Name", text: $title).textInputAutocapitalization(.words)
                            .focused($focused, equals: "name")
                            .submitLabel(submitLabel("name")).onSubmit { next(after: "name") }
                    }
                    ForEach(specs.filter(visible), id: \.self) { s in specRow(s) }
                }
                .listRowBackground(Color.bbPanel)
                ForEach($extra) { $x in
                    Section {
                        if x.custom {
                            TextField("Field name", text: $x.label)
                                .textInputAutocapitalization(.sentences)
                                .focused($focused, equals: x.nameKey)
                                .submitLabel(.next).onSubmit { focused = x.valueKey }
                            if askNames && x.unnamed {
                                Text("Give this field a name").font(.footnote).foregroundStyle(Color.bbError)
                            }
                            Toggle("Hidden", isOn: Binding(get: { x.kind == "concealed" }, set: { x.kind = $0 ? "concealed" : "text" }))
                        }
                        if x.kind == "notes" {
                            TextField(x.label.isEmpty ? "Notes" : x.label, text: $x.value, axis: .vertical).lineLimit(3...8)
                        } else if ["concealed", "password", "card_number", "card_code", "totp"].contains(x.kind) {
                            SecretField(title: x.label.isEmpty ? fieldLabels[x.kind] ?? "Field" : x.label, text: $x.value, contentType: nil, focus: $focused, focusKey: x.valueKey)
                        } else {
                            TextField(x.label.isEmpty ? fieldLabels[x.kind] ?? "Field" : x.label, text: $x.value)
                                .textInputAutocapitalization(.never).autocorrectionDisabled()
                                .focused($focused, equals: x.valueKey)
                        }
                        Button("Remove this field", role: .destructive) { extra.removeAll { $0.id == x.id } }
                    } header: {
                        Text(x.custom ? "Custom field" : (x.label.isEmpty ? fieldLabels[x.kind] ?? "Field" : x.label))
                    }
                    .listRowBackground(Color.bbPanel)
                }
                Section {
                    ForEach(specs.filter { !visible($0) }, id: \.self) { s in
                        Button {
                            added.insert(s.kind)
                            if s.kind == "totp" { scanning = DataScannerViewController.isSupported }
                        } label: {
                            Label(s.kind == "totp" ? "Add one-time code" : "Add note", image: s.kind == "totp" ? "clock" : "plus")
                        }
                    }
                    Button {
                        let field = Extra(kind: "text", label: "", value: "")
                        extra.append(field)
                        // The keyboard opens on its name, once the row is there.
                        Task {
                            try? await Task.sleep(for: .milliseconds(100))
                            focused = field.nameKey
                        }
                    } label: {
                        Label("Add custom field", image: "plus")
                    }
                }
                .listRowBackground(Color.bbPanel)
                if kind != "login" && kind != "card" {
                    Section {
                        Toggle("Runs out on a date", isOn: Binding(get: { expires != nil }, set: { expires = $0 ? Calendar.current.date(byAdding: .year, value: 1, to: Date()) : nil }))
                        if let date = expires {
                            DatePicker("Runs out on", selection: Binding(get: { date }, set: { expires = $0 }), displayedComponents: .date)
                        }
                    } footer: { Text("Optional, for a passport, a warranty or the like. Security reminds you two months before.") }
                    .listRowBackground(Color.bbPanel)
                }
                if kind == "login" {
                    Section {
                        Toggle("Change the password by a date", isOn: Binding(get: { expires != nil }, set: { expires = $0 ? Calendar.current.date(byAdding: .month, value: 6, to: Date()) : nil }))
                        if let date = expires {
                            DatePicker("Change by", selection: Binding(get: { date }, set: { expires = $0 }), in: Date()..., displayedComponents: .date)
                        }
                    } footer: { Text("Optional. Security reminds you 30 days before.") }
                    .listRowBackground(Color.bbPanel)
                }
                Section {
                    Captioned("Tags") {
                        TextField("Work, Bank… separated by commas", text: $tagText).textInputAutocapitalization(.words)
                    }
                } footer: { Text("Tags group items like folders. They show as filters above your list.") }
                .listRowBackground(Color.bbPanel)
                if existing == nil && store.vaults.filter(\.writable).count > 1 {
                    Section {
                        Dropdown("Save to", selection: $target, options: store.vaults.filter(\.writable).map(\.id)) { id in
                            store.vaults.first { $0.id == id }?.name ?? "Vault"
                        }
                    }
                    .listRowBackground(Color.bbPanel)
                }
                if !error.isEmpty { ErrorText(text: error).listRowBackground(Color.clear) }
            }
            .bbScreen()
            .disabled(loading)
            .navigationTitle("\(existing == nil ? "New" : "Edit") \(names[kind] ?? "item")")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: .cancel) { dismiss() } label: { Label("Close", image: "x") }.disabled(busy)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(role: .confirm, action: save) { Label(busy ? "Saving…" : "Save", image: "check") }
                        .disabled(!enabled || title.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
            .task { await fill() }
            .task(id: values["password"] ?? "") {
                let pw = values["password"] ?? ""
                guard kind == "login", !pw.isEmpty else { rating = nil; return }
                try? await Task.sleep(for: .milliseconds(150))
                rating = try? await Api.ratePassword(pw, email: "")
            }
            .fullScreenCover(isPresented: $scanning) {
                QrScanner { text in
                    values["totp"] = text.trimmingCharacters(in: .whitespacesAndNewlines)
                    scanning = false
                } onClose: { scanning = false }
                .ignoresSafeArea()
            }
        }
        .interactiveDismissDisabled(busy)
    }

    private func specRow(_ s: Spec) -> some View {
        Captioned(s.label) { specField(s) }
    }

    @ViewBuilder private func specField(_ s: Spec) -> some View {
        let binding = Binding(get: { values[s.kind] ?? "" }, set: { values[s.kind] = $0 })
        if s.kind == "password" {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    SecretField(title: "Password", text: binding, contentType: .newPassword, focus: $focused, focusKey: s.kind)
                        .submitLabel(submitLabel(s.kind)).onSubmit { next(after: s.kind) }
                    Button {
                        Task {
                            do {
                                let url = values["url"] ?? ""
                                let made = try await Api.password(for: url)
                                values["password"] = made.password
                                fitted = made.fitsSite ? url + "\n" + made.password : nil
                            } catch { self.error = errorMessage(error) }
                        }
                    } label: { Image("refresh") }
                    .buttonStyle(.glass)
                    .accessibilityLabel("Make a new password")
                }
                if let rating { StrengthMeter(score: rating.score, label: rating.label) }
                if fitted == (values["url"] ?? "") + "\n" + (values["password"] ?? "") {
                    Text("Made to fit this website's own password rules.").font(.footnote).foregroundStyle(Color.bbMuted)
                }
            }
        } else if s.multiline {
            TextField(s.label, text: binding, axis: .vertical).lineLimit(4...12)
        } else if s.concealed {
            HStack {
                SecretField(title: s.label, text: binding, prompt: s.placeholder.isEmpty ? s.label : s.placeholder, contentType: nil,
                            focus: $focused, focusKey: s.kind)
                    .keyboardType(s.keyboard)
                    .submitLabel(submitLabel(s.kind)).onSubmit { next(after: s.kind) }
                if s.kind == "totp" && DataScannerViewController.isSupported {
                    Button { scanning = true } label: { Image("scan") }
                        .buttonStyle(.borderless).accessibilityLabel("Scan the QR code")
                }
            }
        } else {
            TextField(s.label, text: binding, prompt: Text(s.placeholder.isEmpty ? s.label : s.placeholder))
                .keyboardType(s.keyboard)
                .textContentType(s.kind == "username" ? .username : s.kind == "url" ? .URL : nil)
                .textInputAutocapitalization(s.kind == "cardholder" ? .words : .never)
                .autocorrectionDisabled()
                .focused($focused, equals: s.kind)
                .submitLabel(submitLabel(s.kind)).onSubmit { next(after: s.kind) }
        }
    }

    private func fill() async {
        guard let item = existing else { return }
        if Preview.isOn { values = Preview.editValues; loading = false; return }
        let kinds = Set((forms[editType(item.type)] ?? []).map(\.kind))
        do {
            var filled: [String: String] = [:]
            var rest: [Extra] = []
            for (i, f) in item.fields.enumerated() {
                let value = f.concealed ? try await Api.revealField(vault.id, item.id, i) : f.value ?? ""
                if kinds.contains(f.kind) && filled[f.kind] == nil && f.label.isEmpty { filled[f.kind] = value }
                else { rest.append(Extra(kind: f.kind, label: f.label, value: value)) }
            }
            values = filled
            extra = rest
        } catch { self.error = errorMessage(error) }
        loading = false
    }

    private func save() {
        guard enabled, !title.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        // A custom field with a value needs a name to be found by.
        if let field = extra.first(where: \.unnamed) {
            askNames = true
            focused = field.nameKey
            return
        }
        busy = true
        error = ""
        var fields = specs.map { FieldInput(kind: $0.kind, label: "", value: values[$0.kind] ?? "") }
        fields += extra.map { FieldInput(kind: $0.kind, label: $0.label, value: $0.value) }
        // A custom field left empty altogether is dropped.
        fields = fields.filter { !($0.kind == "text" || $0.kind == "concealed") || !$0.label.trimmingCharacters(in: .whitespaces).isEmpty || !$0.value.isEmpty }
        let tags = tagText.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd"
        let type = existing.map { forms[$0.type] == nil ? $0.type : kind } ?? kind
        Task {
            do {
                let id = try await Api.saveItem(
                    vault: target, item: existing?.id, type: type, title: title.trimmingCharacters(in: .whitespaces),
                    fields: fields, tags: tags, expires: kind == "card" ? nil : (expires.map { f.string(from: $0) } ?? "")
                )
                values = [:]
                onSaved(id, target, existing == nil)
            } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

/// Apple's own camera scanner, for a one-time code's QR code. What it sees
/// stays on the device.
struct QrScanner: UIViewControllerRepresentable {
    let onScanned: (String) -> Void
    let onClose: () -> Void

    func makeUIViewController(context: Context) -> UINavigationController {
        let scanner = DataScannerViewController(
            recognizedDataTypes: [.barcode(symbologies: [.qr])],
            qualityLevel: .balanced,
            isHighlightingEnabled: true
        )
        scanner.delegate = context.coordinator
        scanner.navigationItem.title = "Scan the QR code"
        scanner.navigationItem.leftBarButtonItem = UIBarButtonItem(
            systemItem: .close, primaryAction: UIAction { _ in onClose() }
        )
        try? scanner.startScanning()
        return UINavigationController(rootViewController: scanner)
    }

    func updateUIViewController(_ controller: UINavigationController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(onScanned: onScanned) }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        let onScanned: (String) -> Void
        private var done = false
        init(onScanned: @escaping (String) -> Void) { self.onScanned = onScanned }

        func dataScanner(_ scanner: DataScannerViewController, didAdd items: [RecognizedItem], allItems: [RecognizedItem]) {
            for item in items {
                if case .barcode(let code) = item, let text = code.payloadStringValue, !done {
                    done = true
                    scanner.stopScanning()
                    onScanned(text)
                }
            }
        }
    }
}

/// A form field with its name in small type above it, so filled-in
/// fields still say what they are.
private struct Captioned<Field: View>: View {
    let caption: String
    @ViewBuilder var field: Field

    init(_ caption: String, @ViewBuilder field: () -> Field) {
        self.caption = caption
        self.field = field()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(caption).font(.caption).foregroundStyle(Color.bbMuted)
            field
        }
        .padding(.vertical, 2)
    }
}
