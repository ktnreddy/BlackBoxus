import SwiftUI
import UIKit

/// Lays its children out in rows, wrapping to the next row when one is
/// full: for tags, which are short and many.
struct FlowLayout: Layout {
    var spacing: CGFloat = 6

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(subviews, width: proposal.width ?? .infinity)
        let height = rows.map(\.height).reduce(0, +) + spacing * CGFloat(max(rows.count - 1, 0))
        let width = rows.map(\.width).max() ?? 0
        return CGSize(width: proposal.width ?? width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for row in arrange(subviews, width: bounds.width) {
            var x = bounds.minX
            for index in row.items {
                let size = subviews[index].sizeThatFits(.unspecified)
                subviews[index].place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
            y += row.height + spacing
        }
    }

    private struct Row { var items: [Int] = []; var width: CGFloat = 0; var height: CGFloat = 0 }

    private func arrange(_ subviews: Subviews, width: CGFloat) -> [Row] {
        var rows: [Row] = [Row()]
        for index in subviews.indices {
            let size = subviews[index].sizeThatFits(.unspecified)
            let needed = rows[rows.count - 1].items.isEmpty ? size.width : rows[rows.count - 1].width + spacing + size.width
            if needed > width && !rows[rows.count - 1].items.isEmpty {
                rows.append(Row())
            }
            var row = rows[rows.count - 1]
            row.width = row.items.isEmpty ? size.width : row.width + spacing + size.width
            row.height = max(row.height, size.height)
            row.items.append(index)
            rows[rows.count - 1] = row
        }
        return rows
    }
}

/// A saved value (a username, a password, an address) that wraps across
/// lines without hyphens. SwiftUI's Text hyphenates long words, which turns
/// "example.com" into "exam- ple.com": wrong for anything someone may copy
/// by hand. Long words break between characters instead.
struct ValueText: UIViewRepresentable {
    let text: String
    var monospaced = false
    var color: UIColor = .label
    /// Digits and symbols in their own colours, so 0 and O, 1 and l are
    /// easy to tell apart (for passwords).
    var coloured = false

    func makeUIView(context: Context) -> UILabel {
        let label = UILabel()
        label.numberOfLines = 0
        label.lineBreakStrategy = []
        label.adjustsFontForContentSizeCategory = true
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        label.isAccessibilityElement = true
        return label
    }

    func updateUIView(_ label: UILabel, context: Context) {
        let style = NSMutableParagraphStyle()
        style.usesDefaultHyphenation = false
        style.hyphenationFactor = 0
        style.lineBreakStrategy = []
        style.lineBreakMode = .byWordWrapping
        let body = UIFont.preferredFont(forTextStyle: .body)
        let font = monospaced
            ? UIFontMetrics(forTextStyle: .body).scaledFont(for: .monospacedSystemFont(ofSize: 17, weight: .regular))
            : body
        let shown = NSMutableAttributedString(string: text, attributes: [
            .font: font, .foregroundColor: color, .paragraphStyle: style,
        ])
        if coloured {
            var at = 0
            for character in text {
                let length = String(character).utf16.count
                let range = NSRange(location: at, length: length)
                if character.isNumber {
                    shown.addAttribute(.foregroundColor, value: UIColor(Color.bbAccentSoft), range: range)
                } else if !character.isLetter && !character.isWhitespace {
                    shown.addAttribute(.foregroundColor, value: UIColor(Color.bbSymbol), range: range)
                }
                at += length
            }
        }
        label.attributedText = shown
        label.accessibilityLabel = text
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView label: UILabel, context: Context) -> CGSize? {
        let width = proposal.width ?? 320
        let size = label.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude))
        return CGSize(width: width, height: ceil(size.height))
    }
}
