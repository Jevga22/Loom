import Foundation
import LoomGeometry

enum LoomChartTextCachePlan {
    static let entryLimit = 1024
    static let roundedKeyOffset = 10_000

    static func clampedScale(_ scale: CGFloat) -> CGFloat {
        scale.isFinite ? max(1, scale) : 1
    }

    static func sizeTenths(size: CGFloat, rounded: Bool) -> Int {
        guard size.isFinite else { return rounded ? roundedKeyOffset : 0 }
        let scaled = (size * 10).rounded()
        guard scaled.isFinite, scaled > CGFloat(Int.min), scaled < CGFloat(Int.max - roundedKeyOffset) else {
            return rounded ? roundedKeyOffset : 0
        }
        return Int(scaled) + (rounded ? roundedKeyOffset : 0)
    }

    static func scaleTenths(scale: CGFloat) -> Int {
        let clamped = clampedScale(scale)
        let scaled = (clamped * 10).rounded()
        guard scaled.isFinite, scaled > 0, scaled < CGFloat(Int.max) else { return 10 }
        return Int(scaled)
    }

    static func pixelDimensions(layoutSize: CGSize, scale: CGFloat) -> (width: Int, height: Int)? {
        let s = clampedScale(scale)
        guard layoutSize.width.isFinite, layoutSize.height.isFinite else { return nil }
        let rawW = ceil(layoutSize.width * s)
        let rawH = ceil(layoutSize.height * s)
        guard rawW.isFinite, rawH.isFinite, rawW > 0, rawH > 0, rawW < CGFloat(Int.max), rawH < CGFloat(Int.max) else { return nil }
        let pw = Int(rawW)
        let ph = Int(rawH)
        guard pw > 0, ph > 0 else { return nil }
        return (pw, ph)
    }

    static func baselineY(ascent: CGFloat) -> CGFloat {
        ascent.isFinite ? ceil(ascent) + 0.5 : 0.5
    }

    static func shouldEvict(count: Int) -> Bool {
        count > entryLimit
    }
}
