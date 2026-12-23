import Foundation
import LoomCore
import LoomGeometry

enum AutomationSnapshotPlan {
    static func changedOrder(zPositions: [Double]) -> [Int]? {
        let order = LoomLayerSnapshotPlan.orderedIndices(zPositions: zPositions)
        return order.elementsEqual(zPositions.indices) ? nil : order
    }

    static func viewPixels(size: CGSize, scale: CGFloat) -> (width: Int, height: Int, scale: CGFloat)? {
        guard size.width.isFinite, size.height.isFinite, size.width > 0, size.height > 0, scale.isFinite, scale > 0 else { return nil }
        let side = CGFloat(LoomRuntimeLimits.bitmapSide), pixels = CGFloat(LoomRuntimeLimits.bitmapPixels)
        let fitted = min(scale, side / size.width, side / size.height, (pixels / (size.width * size.height)).squareRoot())
        return LoomRuntimeLimits.bitmap(width: size.width, height: size.height, scale: fitted, rounding: .down).map { ($0.width, $0.height, fitted) }
    }
}
