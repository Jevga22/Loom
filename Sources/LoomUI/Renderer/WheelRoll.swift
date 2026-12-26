import Foundation
import LoomCore

extension Screen {
    public static var rollsWheel = false
    private static let rollPace = 20.0

    func turn(_ step: ScrollStep, on e: Element, at p: CGPoint) {
        guard Self.rollsWheel, !reducesMotion, step.axis == .vertical, e.kind == .scroll else { return scrollLive(step, on: e, precise: false) }
        let distance = step.newOffset - Double(e.scrollOffset.y), left = wheelRoll.map { $0.element === e && $0.rest * distance > 0 ? $0.rest : 0 } ?? 0
        if left != 0, let roll = wheelRoll { return wheelRoll = (e, p, distance + left, roll.speed, roll.time) }
        wheelRoll = (e, p, distance, 0, clock.now - 1.0 / 60)
        rollWheel()
    }

    @discardableResult
    public func rollWheel() -> Bool {
        let innerRolls = nested.values.reduce(false) { $1.rollWheel() || $0 }
        guard let (e, p, rest, speed, time) = wheelRoll else { return innerRolls }
        guard fieldIsVisible(e) else { wheelRoll = nil; return innerRolls }
        let past = clock.now - time, bend = Self.rollPace * rest - speed, fade = exp(-Self.rollPace * past)
        let left = (rest + bend * past) * fade, part = abs(left) < 1 ? rest : rest - left
        let step = GlideOwner.step(Double(e.scrollOffset.y), Double(e.maxScrollOffset), by: -part)
        if part != 0 { scrollLive(ScrollStep(to: CGFloat(step.offset), of: e), on: e, precise: false) }
        hoverAfterScroll(p)
        wheelRoll = step.moves && part != rest ? (e, p, left, Self.rollPace * left - bend * fade, clock.now) : nil
        return innerRolls || wheelRoll != nil
    }

    public func stopWheel() {
        wheelRoll = nil
        for child in nested.values { child.stopWheel() }
    }
}
