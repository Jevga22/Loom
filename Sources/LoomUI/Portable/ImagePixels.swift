import Foundation
import LoomCore

public extension LoomImage {
    struct Pixels {
        public let width: Int
        public let height: Int
        public let scale: CGFloat
        public let premultipliedRGBA: Data
    }

    var pixels: Pixels? {
        guard size.width > 0, let source = cgImage, let drawn = LoomPixelGrid(source) else { return nil }
        let width = source.width, height = source.height
        guard let result = LoomPixelEffect.rgba.packed(drawn.pixels, width: width, height: height, stride: drawn.bytesPerRow) else { return nil }
        return Pixels(width: width, height: height, scale: CGFloat(width) / size.width, premultipliedRGBA: Data(result))
    }
}
