import Foundation; import LoomApp

public final class LoomWallpaperPattern {
    public private(set) var name = ""
    public private(set) var image: LoomPixelImage?
    private var asked = CGSize.zero
    private let request = LoomImageRequestSlot<LoomPixelImage?>()

    public init() {}

    deinit { request.cancel() }

    func load(_ next: String, from source: LoomImageSource, size: CGSize, scale: CGFloat, arrived: @escaping () -> Void) -> LoomPixelImage? {
        let pixels = CGSize(width: size.width * scale, height: size.height * scale)
        if next != name {
            drop()
            name = next
        } else if pixels.width <= asked.width, pixels.height <= asked.height {
            return image
        }
        asked = pixels
        var sharpens = image != nil
        var synchronous = true
        request.load({ source.loadImage(next, size: size, scale: scale, update: $0) }) { [weak self] image, _ in
            guard let self, image != nil || !sharpens else { return }
            sharpens = false
            self.image = image
            if !synchronous { arrived() }
        }
        synchronous = false
        return image
    }

    public func drop() {
        request.cancel()
        name = ""
        image = nil
    }
}
