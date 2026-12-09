import SwiftUI

/// A choice from a short list. The current choice sits in a glass pill
/// with an up-and-down arrow, so it reads as something to tap, and the
/// list opens as a menu.
struct Dropdown<Value: Hashable, Title: View>: View {
    let name: String
    @Binding var selection: Value
    let options: [Value]
    /// How each choice reads in the menu.
    let text: (Value) -> String
    /// How the current choice reads in the pill, if shorter.
    var short: ((Value) -> String)?
    /// The pill under the title rather than beside it, for long titles.
    var stacked = false
    @ViewBuilder var title: Title
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        // At the largest text sizes the pill goes under its title, so the
        // choice isn't cut short ("Hyphe…").
        let stacked = stacked || typeSize.isAccessibilitySize
        let layout = stacked
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10))
            : AnyLayout(HStackLayout(spacing: 12))
        layout {
            title
            if !stacked { Spacer(minLength: 8) }
            Menu {
                Picker(name, selection: $selection) {
                    ForEach(options, id: \.self) { Text(text($0)).tag($0) }
                }
                .pickerStyle(.inline)
            } label: {
                HStack(spacing: 6) {
                    Text((short ?? text)(selection)).lineLimit(1)
                    Image("chevrons-up-down").sized(14).foregroundStyle(Color.bbMuted)
                }
                .font(.subheadline.weight(.medium))
                .foregroundStyle(Color.bbText)
                .padding(.horizontal, 14)
                .padding(.vertical, 8)
                .glassEffect(.regular.interactive(), in: .capsule)
            }
            .accessibilityLabel(name)
            .accessibilityValue(text(selection))
        }
    }
}

extension Dropdown where Title == Text {
    /// A dropdown titled with plain text.
    init(_ name: String, selection: Binding<Value>, options: [Value], text: @escaping (Value) -> String) {
        self.init(name: name, selection: selection, options: options, text: text) { Text(name) }
    }
}
