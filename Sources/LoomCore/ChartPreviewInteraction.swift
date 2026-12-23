import Foundation

public enum ChartPreviewInteraction {
    public enum Drag: Equatable {
        case lowerHandle(offset: Double)
        case upperHandle(offset: Double)
        case pan(initialRange: ClosedRange<Double>, anchorFraction: Double)
    }

    public enum Hit: Equatable {
        case lowerHandle
        case upperHandle
        case pan
        case recenter

        public var cursor: String {
            switch self {
            case .lowerHandle, .upperHandle: return "resizeLeftRight"
            case .pan: return "openHand"
            case .recenter: return "pointingHand"
            }
        }
    }

    public struct Start: Equatable {
        public let drag: Drag?
        public let range: ClosedRange<Double>?
    }

    public static func hit(at x: CGFloat, in area: CGRect, range: ClosedRange<Double>, paged: Bool) -> Hit {
        let lower = area.minX + CGFloat(range.lowerBound) * area.width
        let upper = area.minX + CGFloat(range.upperBound) * area.width
        let radius: CGFloat = 25
        let inside = min(radius / 2, (upper - lower) / 4)
        if !paged {
            if upper - x > -radius * 1.5 && upper - x < inside { return .upperHandle }
            if x - lower > -radius * 1.5 && x - lower < inside { return .lowerHandle }
        }
        return x >= lower && x <= upper ? .pan : .recenter
    }

    public static func begin(at x: CGFloat, in area: CGRect, range: ClosedRange<Double>, clicks: Int, paged: Bool, pageCount: Int?) -> Start? {
        guard area.width > 1, x.isFinite else { return nil }
        if clicks >= 2 && !paged { return Start(drag: nil, range: 0...1) }
        let fraction = Double((x - area.minX) / area.width)
        switch hit(at: x, in: area, range: range, paged: paged) {
        case .upperHandle:
            return Start(drag: .upperHandle(offset: fraction - range.upperBound), range: nil)
        case .lowerHandle:
            return Start(drag: .lowerHandle(offset: fraction - range.lowerBound), range: nil)
        case .pan:
            return Start(drag: .pan(initialRange: range, anchorFraction: fraction), range: nil)
        case .recenter:
            let next = snap(moved(range, to: fraction - (range.upperBound - range.lowerBound) / 2), pageCount: pageCount)
            return Start(drag: .pan(initialRange: next, anchorFraction: fraction), range: next)
        }
    }

    public static func continueDrag(_ drag: Drag, to x: CGFloat, in area: CGRect, range: ClosedRange<Double>, minRange: Double, pageCount: Int?) -> ClosedRange<Double>? {
        guard area.width > 1, x.isFinite else { return nil }
        let fraction = Double((x - area.minX) / area.width)
        let minimum = min(1, max(0.01, minRange))
        let next: ClosedRange<Double>
        switch drag {
        case let .lowerHandle(offset):
            let lower = max(0, min(range.upperBound - minimum, fraction - offset))
            next = lower...range.upperBound
        case let .upperHandle(offset):
            let upper = min(1, max(range.lowerBound + minimum, fraction - offset))
            next = range.lowerBound...upper
        case let .pan(initial, anchor):
            next = moved(initial, to: initial.lowerBound + fraction - anchor)
        }
        let snapped = snap(next, pageCount: pageCount)
        return abs(snapped.lowerBound - range.lowerBound) > 1e-5 || abs(snapped.upperBound - range.upperBound) > 1e-5 ? snapped : nil
    }

    private static func moved(_ range: ClosedRange<Double>, to start: Double) -> ClosedRange<Double> {
        let span = range.upperBound - range.lowerBound
        let lower = max(0, min(1 - span, start))
        return lower...(lower + span)
    }

    private static func snap(_ range: ClosedRange<Double>, pageCount: Int?) -> ClosedRange<Double> {
        guard let pageCount else { return range }
        return pagedRange(index: pagedIndex(center: (range.lowerBound + range.upperBound) / 2, count: pageCount), count: pageCount)
    }

    public static func adjacentPage(of range: ClosedRange<Double>, offset: Int, count: Int) -> ClosedRange<Double>? {
        let index = pagedIndex(center: (range.lowerBound + range.upperBound) / 2, count: count)
        let next = pagedRange(index: index + offset, count: count)
        return next == range ? nil : next
    }

    static func pagedRange(index: Int, count: Int) -> ClosedRange<Double> {
        guard count > 0 else { return 0...1 }
        let index = max(0, min(count - 1, index))
        return (Double(index) / Double(count))...(Double(index + 1) / Double(count))
    }

    static func pagedIndex(center: Double, count: Int) -> Int {
        guard count > 0, center.isFinite else { return 0 }
        return min(count - 1, Int(max(0, min(1, center)) * Double(count)))
    }
}
