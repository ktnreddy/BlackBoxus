import SwiftUI

/// The site logos shown next to items. They ship inside the app (the Rust
/// core has them); nothing is fetched from the internet. Each is asked
/// for once and kept.
@MainActor
final class SiteLogos: ObservableObject {
    static let shared = SiteLogos()

    @Published private(set) var drawn: [String: SiteLogo] = [:]
    private var asked: Set<String> = []
    private var waiting: Set<String> = []

    /// The logo for `name`, once it's ready; asks for it the first time.
    func logo(_ name: String?) -> SiteLogo? {
        guard let name else { return nil }
        if let logo = drawn[name] { return logo }
        if asked.insert(name).inserted {
            // One request for every logo a screen update asks for.
            if waiting.isEmpty { Task { await askForWaiting() } }
            waiting.insert(name)
        }
        return nil
    }

    private func askForWaiting() async {
        let names = Array(waiting)
        waiting = []
        guard let found = try? await Api.siteLogos(names) else { return }
        drawn.merge(found) { _, new in new }
    }
}

/// A logo's outline, which the core writes with only M, L, C and Z in
/// absolute coordinates on a 24x24 grid.
struct LogoShape: Shape {
    let outline: String

    func path(in rect: CGRect) -> Path {
        var path = Path()
        var numbers: [CGFloat] = []
        var command: Character = " "
        func finish() {
            switch command {
            case "M" where numbers.count >= 2: path.move(to: CGPoint(x: numbers[0], y: numbers[1]))
            case "L" where numbers.count >= 2: path.addLine(to: CGPoint(x: numbers[0], y: numbers[1]))
            case "C" where numbers.count >= 6:
                path.addCurve(to: CGPoint(x: numbers[4], y: numbers[5]),
                              control1: CGPoint(x: numbers[0], y: numbers[1]),
                              control2: CGPoint(x: numbers[2], y: numbers[3]))
            case "Z": path.closeSubpath()
            default: break
            }
            numbers = []
        }
        var token = ""
        func endNumber() {
            if let value = Double(token) { numbers.append(CGFloat(value)) }
            token = ""
        }
        for c in outline {
            if "MLCZ".contains(c) {
                endNumber(); finish(); command = c
            } else if c == " " {
                endNumber()
            } else if c == "-" && !token.isEmpty {
                endNumber(); token = "-"
            } else {
                token.append(c)
            }
        }
        endNumber(); finish()
        let scale = min(rect.width, rect.height) / 24
        return path.applying(CGAffineTransform(scaleX: scale, y: scale)
            .concatenating(CGAffineTransform(translationX: rect.minX, y: rect.minY)))
    }
}

extension Color {
    /// A colour from `#RRGGBB`.
    init(hex: String) {
        let value = UInt32(hex.trimmingCharacters(in: CharacterSet(charactersIn: "#")), radix: 16) ?? 0
        self.init(red: Double((value >> 16) & 0xFF) / 255, green: Double((value >> 8) & 0xFF) / 255, blue: Double(value & 0xFF) / 255)
    }
}
