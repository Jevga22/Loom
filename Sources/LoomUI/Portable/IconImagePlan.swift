import Foundation
import LoomGeometry

enum LoomIconImagePlan {
    static func acceptsVectorSize(_ size: CGSize) -> Bool {
        size.width.isFinite && size.height.isFinite && size.width > 0 && size.height > 0
    }

    static func shouldPrepare(scale: Int, rastered: Set<Int>) -> Bool {
        (scale == 1 || scale == 2) && !rastered.contains(scale)
    }

    static func matchingMaskIndex(pixelsWide: Int, pixelsHigh: Int, maskSizes: [(width: Int, height: Int)]) -> Int? {
        guard pixelsWide > 0 else { return nil }
        return maskSizes.firstIndex { $0.width == pixelsWide && $0.height == pixelsHigh }
    }

    static func bitmapBytes(bytesPerRow: Int, height: Int) -> Int {
        guard bytesPerRow > 0, height > 0 else { return 0 }
        let (product, overflow) = bytesPerRow.multipliedReportingOverflow(by: height)
        return overflow ? Int.max : product
    }
}
