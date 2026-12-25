import ImageIO
import SwiftUI

/// Whether a file's name is one of a picture the app can show.
func isPicture(_ name: String) -> Bool {
    ["png", "jpg", "jpeg", "gif", "webp", "heic", "heif"].contains((name as NSString).pathExtension.lowercased())
}

/// An attached picture ready to draw, turned the way it was taken.
struct ShownPicture: Identifiable {
    let id = UUID()
    let name: String
    let image: UIImage

    init(name: String, image: UIImage) {
        self.name = name
        self.image = image
    }

    /// Nil for one iOS can't draw. At most 3,000 pixels a side: sharp when
    /// zoomed, without filling the memory.
    init?(_ picture: Picture) {
        guard let data = Data(base64Encoded: picture.data),
              let source = CGImageSourceCreateWithData(data as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
              let drawn = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true,
                  kCGImageSourceCreateThumbnailWithTransform: true,
                  kCGImageSourceThumbnailMaxPixelSize: 3000,
              ] as CFDictionary) else { return nil }
        self.init(name: picture.name, image: UIImage(cgImage: drawn))
    }
}

/// An attached picture over the whole screen: pinch or double tap to zoom.
/// Nothing of it is written to the device.
struct PictureScreen: View {
    let picture: ShownPicture
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @State private var scale: CGFloat = 1
    @State private var before: CGFloat = 1
    @State private var at: CGSize = .zero
    @State private var from: CGSize = .zero

    var body: some View {
        NavigationStack {
            GeometryReader { space in
                Image(uiImage: picture.image)
                    .resizable()
                    .scaledToFit()
                    .frame(width: space.size.width, height: space.size.height)
                    .scaleEffect(scale)
                    .offset(at)
                    .contentShape(Rectangle())
                    .gesture(
                        MagnifyGesture()
                            .onChanged { scale = min(8, max(1, before * $0.magnification)); at = held(at, space.size) }
                            .onEnded { _ in before = scale }
                            .simultaneously(with: DragGesture()
                                .onChanged {
                                    at = held(CGSize(width: from.width + $0.translation.width, height: from.height + $0.translation.height), space.size)
                                }
                                .onEnded { _ in from = at })
                    )
                    .onTapGesture(count: 2) {
                        withAnimation {
                            scale = scale > 1 ? 1 : 2.5
                            before = scale
                            at = .zero
                            from = .zero
                        }
                    }
                    .accessibilityLabel(picture.name)
            }
            .clipped()
            .background(Color.black)
            .navigationTitle(picture.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button { dismiss() } label: { Label("Close", image: "x") }.tint(Color.bbText)
                }
            }
        }
        // Not left on screen for the app switcher's picture.
        .privacySensitive()
        .onChange(of: phase) { _, now in if now == .background { dismiss() } }
    }

    /// Never dragged out of sight.
    private func held(_ to: CGSize, _ space: CGSize) -> CGSize {
        let x = space.width * (scale - 1) / 2, y = space.height * (scale - 1) / 2
        return CGSize(width: min(x, max(-x, to.width)), height: min(y, max(-y, to.height)))
    }
}
