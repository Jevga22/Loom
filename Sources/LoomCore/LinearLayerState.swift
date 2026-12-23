import Foundation

package struct LoomLinearLayerState {
    package private(set) var frame = CGRect.zero
    package private(set) var radius: CGFloat = 0

    package init() {}

    package mutating func place(_ next: CGRect) -> (position: Bool, bounds: Bool) {
        let previous = frame
        guard previous != next else { return (false, false) }
        frame = next
        return (previous.origin != next.origin, previous.size != next.size)
    }

    package mutating func round(_ next: CGFloat) -> Bool {
        guard radius != next else { return false }
        radius = next
        return true
    }

    package static func imageBounds(width: Int, height: Int, scale: CGFloat) -> CGRect {
        let divisor = max(1, scale)
        return CGRect(x: 0, y: 0, width: CGFloat(width) / divisor, height: CGFloat(height) / divisor)
    }

    package mutating func didShowImage(size: CGSize) {
        frame.size = size
    }

    package static let slideDuration = 0.2

    package static func slideTiming(_ curve: LoomCurve) -> LoomTiming {
        switch curve.kind {
        case let .timing(name): return .named(name)
        case let .bezier(a, b, c, d): return .bezier(a, b, c, d)
        case .spring: return .named("linear")
        }
    }
}
