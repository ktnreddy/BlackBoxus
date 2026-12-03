import SwiftUI

/// Makes a password or passphrase to copy (`GeneratorTab.svelte`).
struct GeneratorTab: View {
    @EnvironmentObject private var store: VaultStore
    @AppStorage("generator.kind") private var kind = "passphrase"
    @AppStorage("generator.length") private var length = 20.0
    @AppStorage("generator.digits") private var digits = true
    @AppStorage("generator.symbols") private var symbols = true
    @AppStorage("generator.words") private var words = 4.0
    @AppStorage("generator.separator") private var separator = "-"
    @AppStorage("generator.number") private var number = true
    @State private var result: Generated? = Preview.generated
    @State private var error = ""
    @State private var round = 0

    private var key: String { "\(kind)\(length)\(digits)\(symbols)\(words)\(separator)\(number)\(round)" }
    private var score: Int { result.map { ["Very strong": 4, "Strong": 3, "Fair": 2][$0.label] ?? 1 } ?? 0 }

    var body: some View {
        NavigationStack {
            Form {
                Picker("Kind", selection: $kind) {
                    Text("Passphrase").tag("passphrase")
                    Text("Random").tag("random")
                }
                .pickerStyle(.segmented)
                .listRowBackground(Color.clear)
                Section {
                    VStack(alignment: .leading, spacing: 16) {
                        Text(styled).font(.system(size: 24, design: .monospaced)).textSelection(.enabled)
                            .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                            .privacySensitive()
                        if let result {
                            StrengthMeter(score: score, label: "\(result.label) · \(kind == "passphrase" ? "\(Int(words)) words" : "\(Int(length)) characters")")
                        }
                        ErrorText(text: error)
                        HStack(spacing: 12) {
                            Button { round += 1 } label: { Label("New one", systemImage: "arrow.triangle.2.circlepath").frame(maxWidth: .infinity) }
                                .buttonStyle(.glass)
                            Button {
                                guard let r = result else { return }
                                Task {
                                    do { try await Api.copyText(r.password); store.notify("Copied · clears in 30 s") } catch { store.notify(errorMessage(error)) }
                                }
                            } label: { Label("Copy", systemImage: "doc.on.doc").frame(maxWidth: .infinity) }
                            .buttonStyle(.glassProminent)
                            .disabled(result == nil)
                        }
                        .controlSize(.large)
                    }
                    .padding(.vertical, 8)
                }
                .listRowBackground(Color.bbPanel)
                Section {
                    if kind == "passphrase" {
                        LabeledContent("Words", value: "\(Int(words))")
                        Slider(value: $words, in: 3...10, step: 1) { Text("Words") }
                        Picker("Separator", selection: $separator) {
                            Text("-").tag("-")
                            Text(".").tag(".")
                            Text("Space").tag(" ")
                        }
                        Toggle("Add a number", isOn: $number)
                    } else {
                        LabeledContent("Length", value: "\(Int(length))")
                        Slider(value: $length, in: 8...64, step: 1) { Text("Length") }
                        Toggle("Numbers", isOn: $digits)
                        Toggle("Symbols", isOn: $symbols)
                    }
                } footer: {
                    Text(kind == "passphrase"
                         ? "Words come from the EFF list. Nothing you make here is saved unless you put it in an item."
                         : "Nothing you make here is saved unless you put it in an item.")
                }
                .listRowBackground(Color.bbPanel)
            }
            .bbScreen()
            .navigationTitle("Generator")
            .task(id: key) {
                if Preview.isOn { return }
                do {
                    result = kind == "random"
                        ? try await Api.randomPassword(length: Int(length), digits: digits, symbols: symbols)
                        : try await Api.passphrase(words: Int(words), separator: separator, number: number)
                    error = ""
                } catch { self.error = errorMessage(error) }
            }
            // Don't keep a password on screen after leaving the tab.
            .onDisappear { result = nil }
        }
    }

    /// Every other word tinted, so a passphrase is easier to read.
    private var styled: AttributedString {
        let pw = result?.password ?? ""
        guard kind == "passphrase", !separator.isEmpty else { return AttributedString(pw) }
        var out = AttributedString()
        let parts = pw.components(separatedBy: separator)
        for (i, w) in parts.enumerated() {
            var piece = AttributedString(w)
            if i % 2 == 1 && !w.allSatisfy(\.isNumber) { piece.foregroundColor = .bbAccentSoft }
            out += piece
            if i < parts.count - 1 { out += AttributedString(separator) }
        }
        return out
    }
}
