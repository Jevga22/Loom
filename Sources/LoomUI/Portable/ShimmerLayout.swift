import Foundation
import LoomCore
import LoomGeometry

enum LoomShimmerLayout {
    static let staticPeriod: Double = LoomShimmerMotion.staticPeriod
    static let bandThickness: CGFloat = 16
    static let cacheLimit = 16
    static let maxCornerPixels = 512
    static let gradientLocations: [CGFloat] = [0, 0.5, 1]

    struct NineSlice: Equatable {
        let radius: CGFloat
        let inset: Int
        let side: Int

        var bounds: CGRect { CGRect(x: 0, y: 0, width: side, height: side) }

        var contentsCenter: CGRect {
            let n = CGFloat(side)
            let c = (n - 1) / 2
            return CGRect(x: c / n, y: c / n, width: 1 / n, height: 1 / n)
        }
    }

    struct BandBitmap: Equatable {
        let size: CGSize
        let width: Int
        let height: Int
        let end: CGPoint
    }

    static func nineSlice(radius: CGFloat, scale: CGFloat) -> NineSlice? {
        let r = radius * scale
        guard r > 0, r <= CGFloat(maxCornerPixels) else { return nil }
        let c = Int(r.rounded(.up))
        return NineSlice(radius: r, inset: c, side: 2 * c + 1)
    }

    static func contentsCenter(pixelWidth: Int) -> CGRect {
        let n = CGFloat(pixelWidth)
        let c = (n - 1) / 2
        return CGRect(x: c / n, y: c / n, width: 1 / n, height: 1 / n)
    }

    static func bandBitmap(band: CGFloat, vertical: Bool) -> BandBitmap? {
        guard band > 0, band <= CGFloat(LoomRuntimeLimits.bitmapPixels) / bandThickness else { return nil }
        let size = vertical ? CGSize(width: bandThickness, height: band) : CGSize(width: band, height: bandThickness)
        let w = Int(size.width.rounded(.up))
        let h = Int(size.height.rounded(.up))
        let end = vertical ? CGPoint(x: 0, y: size.height) : CGPoint(x: size.width, y: 0)
        return BandBitmap(size: size, width: w, height: h, end: end)
    }

    static func effectiveScale(_ scale: CGFloat) -> CGFloat {
        max(1, scale)
    }

    static func staticGroupDuration(_ duration: Double) -> Double {
        max(staticPeriod, duration)
    }

    static func evictFIFO<Key: Hashable, Value>(
        cache: inout [Key: Value],
        order: inout [Key],
        inserting key: Key,
        value: Value,
        limit: Int = cacheLimit
    ) {
        if cache[key] == nil {
            if order.count >= limit { cache.removeValue(forKey: order.removeFirst()) }
            order.append(key)
        }
        cache[key] = value
    }
}
