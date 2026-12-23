import Foundation
import LoomGeometry

public enum LoomImageTransformOptionsPlan {
    public static func cacheKey(name: String, size: CGSize, scale: CGFloat, optionsKey: String) -> String {
        "\(name)|\(size.width)x\(size.height)@\(scale)|\(optionsKey)"
    }

    public static func clampedSize(_ size: CGSize, topLeft: CGFloat, topRight: CGFloat) -> CGSize {
        let minSide = topLeft + topRight
        return CGSize(width: max(size.width, minSide), height: max(size.height, minSide))
    }

    public static func drawingSize(boundingSize: CGSize) -> CGSize {
        CGSize(width: max(boundingSize.width, 1), height: max(boundingSize.height, 1))
    }

    public static func hasValidPixelBuffer(bytesPerRow: Int, dataCount: Int, height: Int) -> Bool {
        bytesPerRow > 0 && height >= 0 && dataCount / bytesPerRow >= height
    }

    public static func copiedRowIndex(y: Int, height: Int, flippingRows: Bool) -> Int {
        flippingRows ? height - 1 - y : y
    }
}
