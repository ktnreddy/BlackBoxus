import SwiftUI

/// The BlackBoxus colours (apps/desktop/src/app.css). The bars, tab bar,
/// sheets and controls are Apple's own, so they take on Liquid Glass; the
/// content under them stays solid, so secrets are never shown on glass.
extension Color {
    static let bbBackground = Color(red: 0x0B / 255, green: 0x0B / 255, blue: 0x0C / 255)
    static let bbPanel = Color(red: 0x15 / 255, green: 0x15 / 255, blue: 0x17 / 255)
    static let bbPanel2 = Color(red: 0x1C / 255, green: 0x1C / 255, blue: 0x1F / 255)
    static let bbLine = Color(red: 0x2A / 255, green: 0x2A / 255, blue: 0x2E / 255)
    static let bbText = Color(red: 0xF4 / 255, green: 0xF4 / 255, blue: 0xF5 / 255)
    static let bbSoft = Color(red: 0xD4 / 255, green: 0xD4 / 255, blue: 0xD8 / 255)
    static let bbMuted = Color(red: 0xA1 / 255, green: 0xA1 / 255, blue: 0xAA / 255)
    static let bbAccent = Color(red: 0xFF / 255, green: 0x6A / 255, blue: 0x1A / 255)
    static let bbAccentSoft = Color(red: 0xFF / 255, green: 0xB2 / 255, blue: 0x7F / 255)
    static let bbError = Color(red: 0xFC / 255, green: 0xA5 / 255, blue: 0xA5 / 255)
    static let bbGood = Color(red: 0x86 / 255, green: 0xEF / 255, blue: 0xAC / 255)
    static let bbFair = Color(red: 0xFB / 255, green: 0xBF / 255, blue: 0x24 / 255)

    /// A letter badge's tint, the same hash as the other apps (tint.ts).
    static func tint(for name: String) -> Color {
        let tints: [Color] = [.bbAccentSoft, Color(red: 0.576, green: 0.773, blue: 0.992), .bbSoft, .bbText,
                              Color(red: 0.988, green: 0.827, blue: 0.302), .bbGood, .bbError]
        var hash: UInt32 = 0
        for scalar in name.unicodeScalars { hash = hash &* 31 &+ scalar.value }
        return tints[Int(hash % UInt32(tints.count))]
    }
}

extension View {
    /// The solid content background, behind lists and forms.
    func bbScreen() -> some View {
        modifier(ReadableWidth()).scrollContentBackground(.hidden).background(Color.bbBackground.ignoresSafeArea())
    }
}

extension Image {
    /// An icon from the app's set (Assets.xcassets/Icons), drawn [size] points wide.
    func sized(_ size: CGFloat) -> some View {
        resizable().scaledToFit().frame(width: size, height: size)
    }
}

/// The BlackBoxus logo, with rounded corners like the app icon.
struct Logo: View {
    var size: CGFloat = 64
    var body: some View {
        Image("Logo").resizable().frame(width: size, height: size)
            .clipShape(.rect(cornerRadius: size * 0.225, style: .continuous))
            .accessibilityLabel("BlackBoxus")
    }
}

/// What to call this device in text: "iPhone" or "iPad".
enum Device {
    @MainActor static let name = UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone"
}

/// Keeps lists and forms a readable width on a big iPad screen, centred,
/// while the background still fills it.
private struct ReadableWidth: ViewModifier {
    @State private var margin: CGFloat = 0

    func body(content: Content) -> some View {
        content
            // Only on a wide screen; otherwise the list keeps its own
            // margins and rounded sections.
            .contentMargins(.horizontal, margin > 0 ? margin : nil, for: .scrollContent)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
                margin = max(0, (width - 760) / 2)
            }
    }
}

/// A square badge for an item or vault: its site's logo when there is
/// one, otherwise an icon or its first letter.
struct LetterBadge: View {
    let name: String
    var size: CGFloat = 40
    var icon: String?
    var logo: String?
    @ObservedObject var logos = SiteLogos.shared

    var body: some View {
        let drawn = logos.logo(logo)
        ZStack {
            RoundedRectangle(cornerRadius: size * 0.3, style: .continuous)
                .fill(drawn.map { $0.light ? Color.white : Color(red: 0.165, green: 0.165, blue: 0.18) } ?? Color.bbPanel2)
            if let drawn {
                Image(uiImage: drawn.image).resizable().interpolation(.high).scaledToFit()
                    .frame(width: size * 0.62, height: size * 0.62)
            } else if let icon {
                Image(icon).sized(size * 0.46).foregroundStyle(Color.tint(for: name))
            } else {
                Text(name.first.map { String($0).uppercased() } ?? "?")
                    .font(.system(size: size * 0.42, weight: .semibold))
                    .foregroundStyle(Color.tint(for: name))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// An error line under a form.
struct ErrorText: View {
    let text: String
    var body: some View {
        if !text.isEmpty {
            Text(text).font(.callout).foregroundStyle(Color.bbError).accessibilityAddTraits(.isStaticText)
        }
    }
}

/// The password strength meter: four bars and words.
struct StrengthMeter: View {
    let score: Int
    let label: String
    var body: some View {
        let color: Color = score >= 4 ? .bbGood : score <= 1 ? .bbMuted : .bbFair
        HStack(spacing: 8) {
            HStack(spacing: 3) {
                ForEach(1...4, id: \.self) { n in
                    Capsule().fill(score >= n ? color : Color.bbLine).frame(height: 5)
                }
            }
            .frame(width: 120)
            Text(label).font(.footnote).foregroundStyle(color)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Strength: \(label)")
    }
}

/// A password field with a show button, in the mono font while shown.
struct SecretField: View {
    let title: String
    @Binding var text: String
    var prompt: String?
    var contentType: UITextContentType? = .password
    @State private var shown = false

    var body: some View {
        HStack {
            Group {
                if shown {
                    TextField(title, text: $text, prompt: prompt.map { Text($0) })
                        .font(.body.monospaced())
                } else {
                    SecureField(title, text: $text, prompt: prompt.map { Text($0) })
                }
            }
            .textContentType(contentType)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            Button {
                shown.toggle()
            } label: {
                Image(shown ? "eye-off" : "eye")
            }
            .buttonStyle(.borderless)
            .foregroundStyle(Color.bbMuted)
            .accessibilityLabel(shown ? "Hide \(title)" : "Show \(title)")
        }
    }
}

/// A short note that slides up from the bottom for a few seconds.
@MainActor
final class Toaster: ObservableObject {
    @Published private(set) var text = ""
    private var job: Task<Void, Never>?

    func show(_ text: String, seconds: Double = 3.5) {
        self.text = text
        job?.cancel()
        job = Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            if !Task.isCancelled { self?.text = "" }
        }
    }
}

struct ToastView: View {
    @ObservedObject var toaster: Toaster
    var body: some View {
        VStack {
            Spacer()
            if !toaster.text.isEmpty {
                Label(toaster.text, image: "circle-check")
                    .font(.callout.weight(.medium))
                    .padding(.horizontal, 18)
                    .padding(.vertical, 12)
                    .glassEffect(.regular, in: .capsule)
                    .padding(.horizontal, 16)
                    .padding(.bottom, 72)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .accessibilityAddTraits(.updatesFrequently)
            }
        }
        .animation(.smooth, value: toaster.text)
        .allowsHitTesting(false)
    }
}

/// Dates the way this device writes them.
enum Dates {
    static func day(_ ms: Int64) -> String {
        Date(timeIntervalSince1970: Double(ms) / 1000).formatted(date: .abbreviated, time: .omitted)
    }
    static func dayTime(_ ms: Int64) -> String {
        Date(timeIntervalSince1970: Double(ms) / 1000).formatted(date: .abbreviated, time: .shortened)
    }
    static func edited(_ ms: Int64) -> String {
        let days = Int((Date().timeIntervalSince1970 * 1000 - Double(ms)) / 86_400_000)
        switch days {
        case ..<1: return "Edited today"
        case 1: return "Edited yesterday"
        case 2..<30: return "Edited \(days) days ago"
        default: return "Edited \(day(ms))"
        }
    }
    static var today: String {
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.dateFormat = "yyyy-MM-dd"
        return f.string(from: Date())
    }
}

func fileSize(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
}

/// Field labels, as the other apps write them.
let fieldLabels: [String: String] = [
    "username": "Username", "password": "Password", "url": "Website", "notes": "Notes",
    "totp": "One-time code", "cardholder": "Name on card", "card_number": "Card number",
    "card_expiry": "Expires", "card_code": "Security code", "text": "Text", "concealed": "Hidden text",
]

func label(_ f: FieldView) -> String { f.label.isEmpty ? fieldLabels[f.kind] ?? "Field" : f.label }

let typeNames = ["login": "Login", "note": "Secure note", "card": "Card", "identity": "Identity", "api": "API credential"]

func typeIcon(_ type: String) -> String? {
    switch type {
    case "card": "card"
    case "note": "note"
    case "identity": "identity"
    case "api": "api"
    default: nil
    }
}
