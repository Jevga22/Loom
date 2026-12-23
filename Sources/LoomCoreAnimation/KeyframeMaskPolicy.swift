import Foundation

public struct MaskAnimationBeginTimePlan: Equatable {
    public let beginTime: Double?
    public let fillModeBackwards: Bool

    public init(beginTime: Double?, fillModeBackwards: Bool) {
        self.beginTime = beginTime
        self.fillModeBackwards = fillModeBackwards
    }
}

public enum LoomKeyframeMaskPolicy {
    public static let matrixKey = "loom.kf.matrix"
    public static let maskKey = "loom.kf.maskRect"
    public static let maskName = "loom.kf.mask"
    public static let marker = "loom.kf.matrix"
    public static let serialKey = "loom.kf.serial"
    public static let startKey = "loom.kf.start"
    public static let vertices = 12

    public static func anchorPoint(in bounds: CGRect, normalized: CGPoint) -> CGPoint {
        CGPoint(x: bounds.minX + normalized.x * bounds.width, y: bounds.minY + normalized.y * bounds.height)
    }

    public static func usesPoseMatrices(poseCount: Int, rectCount: Int) -> Bool {
        poseCount == rectCount
    }

    public static func translationOffset(xs: [Double]?, ys: [Double]?, index: Int) -> CGPoint? {
        let dx = xs?[index] ?? 0
        let dy = ys?[index] ?? 0
        guard dx != 0 || dy != 0 else { return nil }
        return CGPoint(x: dx, y: dy)
    }

    public static func zRowConjugation(m31: CGFloat, m32: CGFloat, m34: CGFloat, scale: CGSize, pivot: CGPoint) -> (m31: CGFloat, m32: CGFloat) {
        let sx = scale.width == 0 ? 1 : scale.width
        let sy = scale.height == 0 ? 1 : scale.height
        return (m31 * sx + m34 * pivot.x, m32 * sy + m34 * pivot.y)
    }

    public static func canReuseDetachedMask(sourceSerial: Int?, detachedSerial: Int?, detachedSize: CGSize, targetSize: CGSize) -> Bool {
        sourceSerial == detachedSerial && detachedSize == targetSize
    }

    public static func flipTransformParameters(flips: Bool, height: CGFloat) -> (a: CGFloat, b: CGFloat, c: CGFloat, d: CGFloat, tx: CGFloat, ty: CGFloat) {
        flips ? (1, 0, 0, -1, 0, height) : (1, 0, 0, 1, 0, 0)
    }

    public static func animationBeginTimePlan(beginTime: Double, storedStart: Double?) -> MaskAnimationBeginTimePlan {
        if beginTime != 0 { return MaskAnimationBeginTimePlan(beginTime: beginTime, fillModeBackwards: false) }
        if let storedStart { return MaskAnimationBeginTimePlan(beginTime: storedStart, fillModeBackwards: true) }
        return MaskAnimationBeginTimePlan(beginTime: nil, fillModeBackwards: false)
    }
}
