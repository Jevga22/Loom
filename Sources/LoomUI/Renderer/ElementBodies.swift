import Foundation
import LoomCore

struct BodyPlacement {
    let shift: CGPoint
    let turn: Affine
    private let whole: Affine?

    init(pose: Affine) { (shift, turn, whole) = (.zero, Affine(), pose) }

    init(shift: CGPoint, cos: Double, sin: Double) {
        self.shift = shift
        turn = Affine(a: cos, b: sin, c: -sin, d: cos)
        whole = nil
    }

    func pose(_ look: Turn, _ frame: CGRect) -> Affine {
        if let whole { return whole }
        var own = look
        (own.x, own.y, own.angle) = (0, 0, 0)
        let x = Double(frame.midX), y = Double(frame.midY)
        return own.pose(frame).then(.translation(-x, -y)).then(turn).then(.translation(x + Double(shift.x), y + Double(shift.y)))
    }
}

protocol ElementBodies: AnyObject {
    func placement(of element: Element) -> BodyPlacement?
    func hides(_ element: Element) -> Bool
    func camera(of container: Element) -> Affine?
}

extension Affine {
    func inside(_ container: Element, _ bodies: ElementBodies?) -> Affine {
        let shown = bodies?.camera(of: container).map(then) ?? self
        guard container.kind.isScroll else { return shown }
        return shown.then(.translation(-Double(container.scrollOffset.x), -Double(container.scrollOffset.y)))
    }
}
