import Foundation

/// A site's password rules, in the format Safari reads
/// (`minlength: 12; required: lower; allowed: upper, digit, special`),
/// turned into what BlackBoxus's generator takes: a length, and whether
/// symbols may be used. Rules we can't follow exactly (a custom set of
/// symbols) get letters and digits only, which such sites always allow.
struct PasswordRules {
    let length: Int
    let symbols: Bool

    init(_ text: String) {
        var shortest = 0
        var longest = Int.max
        var classes: [String] = []
        for part in text.split(separator: ";") {
            let pair = part.split(separator: ":", maxSplits: 1)
            guard pair.count == 2 else { continue }
            let name = pair[0].trimmingCharacters(in: .whitespaces).lowercased()
            let value = pair[1].trimmingCharacters(in: .whitespaces).lowercased()
            switch name {
            case "minlength": if let n = Int(value) { shortest = max(shortest, n) }
            case "maxlength": if let n = Int(value) { longest = min(longest, n) }
            case "required", "allowed": classes.append(value)
            default: break
            }
        }
        symbols = classes.isEmpty || classes.contains { $0.contains("special") || $0.contains("ascii-printable") }
        // 20 by default; more if the site wants more, fewer only if it must.
        length = max(8, min(max(20, shortest), longest, 64))
    }
}
