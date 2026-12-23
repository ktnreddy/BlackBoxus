import SwiftUI

/// Makes a password or passphrase to copy (`GeneratorTab.svelte`).
struct GeneratorTab: View {
    @EnvironmentObject private var store: VaultStore
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var copied = false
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
                        Text(styled).font(.system(size: 22, design: .monospaced)).textSelection(.enabled)
                            .minimumScaleFactor(0.8)
                            // A new password rolls in.
                            .contentTransition(.numericText())
                            .animation(reduceMotion ? nil : .snappy, value: result?.password)
                            .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                            .privacySensitive()
                        if let result {
                            StrengthMeter(score: score, label: "\(result.label) · \(kind == "passphrase" ? "\(Int(words)) words" : "\(Int(length)) characters")", green: true)
                        }
                        ErrorText(text: error)
                        (typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 12)) : AnyLayout(HStackLayout(spacing: 12))) {
                            Button { round += 1 } label: { buttonLabel("New one", icon: "refresh") }
                                .buttonStyle(.glass)
                            Button {
                                guard let r = result else { return }
                                Task {
                                    do {
                                        if !Preview.isOn { try await Api.copyText(r.password) }
                                        Haptics.done()
                                        copied = true
                                        store.notify("Copied · clears in 30 s")
                                        try? await Task.sleep(for: .seconds(1.2))
                                        copied = false
                                    } catch { store.notify(errorMessage(error)) }
                                }
                            } label: {
                                HStack(spacing: 8) {
                                    CopyIcon(done: copied).frame(width: 18, height: 18)
                                    Text("Copy").fontWeight(.semibold)
                                }
                                .frame(maxWidth: .infinity)
                                .foregroundStyle(.white)
                            }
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
                        sliderRow("Words", value: $words, in: 3...10)
                        Dropdown(name: "Separator", selection: $separator, options: ["-", ".", " "],
                                 text: { ["-": "Hyphen (-)", ".": "Dot (.)"][$0] ?? "Space" }) { Text("Separator") }
                        Toggle("Add a number", isOn: $number)
                    } else {
                        sliderRow("Length", value: $length, in: 8...64)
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
            .listSectionSpacing(.compact)
            .bbScreen()
            .navigationTitle("Generator")
            .task(id: key) {
                if Preview.isOn {
                    if round > 0 { result = Generated(password: ["velvet-cinder3-meadow-falcon", "ripple-summit-tundra8-orbit"][round % 2], bits: 58, label: "Very strong") }
                    return
                }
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

    /// An icon and words, close together, centred in a full-width button.
    private func buttonLabel(_ title: String, icon: String) -> some View {
        HStack(spacing: 8) {
            Image(icon).sized(18)
            Text(title).fontWeight(.semibold)
        }
        .frame(maxWidth: .infinity)
    }

    /// A name and its number on one line, the slider under them, in one row.
    /// The slider moves smoothly and settles on whole numbers.
    private func sliderRow(_ title: String, value: Binding<Double>, in range: ClosedRange<Double>) -> some View {
        VStack(spacing: 6) {
            HStack {
                Text(title)
                Spacer()
                Text("\(Int(value.wrappedValue))").monospacedDigit().foregroundStyle(Color.bbMuted)
            }
            Slider(value: Binding(get: { value.wrappedValue }, set: { value.wrappedValue = $0.rounded() }), in: range) {
                Text(title)
            }
            .accessibilityValue("\(Int(value.wrappedValue))")
            // A light tick at each step.
            .sensoryFeedback(.selection, trigger: value.wrappedValue)
        }
        .padding(.vertical, 4)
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
