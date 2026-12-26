import Foundation
import LoomGeometry

public enum LoomGlassPressMotion: Equatable {
    case immediate, liftOn, liftOff

    public init(animated: Bool, tracking: Bool) { self = animated ? (tracking ? .liftOn : .liftOff) : .immediate }

    public var timing: LoomCurve? {
        switch self {
        case .immediate: return nil
        case .liftOn: return Self.liftOnTiming
        case .liftOff: return Self.liftOffTiming
        }
    }

    private static let liftOnTiming = LoomGlassPressSpringParameters.liftOn.curve
    private static let liftOffTiming = LoomGlassPressSpringParameters.liftOff.curve
}

public final class LoomGlassPull {
    public typealias Press = (Element, LoomTransform3D?, LoomGlassPressMotion) -> Bool

    public private(set) weak var element: Element?
    private let start: CGPoint
    private let press: Press

    public init?(on element: Element, at start: CGPoint, press: @escaping Press) {
        self.element = element
        self.start = start
        self.press = press
        guard update(start, tracking: true, animated: true) else { return nil }
    }

    public func drag(to point: CGPoint) { update(point, tracking: true, animated: false) }

    public func end(animated: Bool) { update(start, tracking: false, animated: animated) }

    @discardableResult
    private func update(_ point: CGPoint, tracking: Bool, animated: Bool) -> Bool {
        guard let element else { return false }
        let delta = LoomGlassTouchPlan.delta(from: start, to: point, tracking: tracking)
        let stretch = tracking ? LoomGlassTouchPlan.stretch(size: element.frame.size, tracking: tracking, delta: delta) : nil
        return press(element, stretch?.transform, LoomGlassPressMotion(animated: animated, tracking: tracking))
    }
}
