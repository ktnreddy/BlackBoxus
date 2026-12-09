import SwiftUI
import UIKit

/// A site logo ready to show: the picture, whether its tile is white, and
/// whether it fills the whole tile (a logo that is itself a square, like
/// Netflix's, rather than a small square inside a white one).
struct DrawnLogo {
    let image: UIImage
    let light: Bool
    var full = false
}

/// The site logos shown next to items. They ship inside the app and the
/// Rust core draws them; nothing is fetched from the internet. Each is
/// asked for once and kept.
@MainActor
final class SiteLogos: ObservableObject {
    static let shared = SiteLogos()

    /// Big enough for the item page's 60-point tile at 3x.
    private static let size = 128

    @Published private(set) var drawn: [String: DrawnLogo] = [:]
    private var asked: Set<String> = []
    private var waiting: Set<String> = []

    /// The logo for `name`, once it's ready; asks for it the first time.
    func logo(_ name: String?) -> DrawnLogo? {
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
        guard let found = try? await Api.siteLogos(names, size: Self.size) else { return }
        for (name, logo) in found {
            guard let data = Data(base64Encoded: logo.png),
                  let image = UIImage(data: data, scale: 3) else { continue }
            drawn[name] = DrawnLogo(image: image, light: logo.tile != "dark", full: logo.tile == "full")
        }
    }
}
