import Foundation
import LoomCore

struct LoomSwipeWheel<Held> {
    enum State {
        case idle
        case waitingForDirection(Held)
        case tracking(translation: CGFloat, skipsNextChange: Bool)
        case suppressingMomentum
    }

    enum Step: Equatable {
        case ignore
        case report
        case update(CGFloat)
        case end(translation: CGFloat, updates: Bool, cancelled: Bool, consumes: Bool)
    }

    private(set) var state = State.idle

    var isTracking: Bool {
        guard case .tracking = state else { return false }
        return true
    }

    static func isVertical(dx: CGFloat, dy: CGFloat) -> Bool { dy != 0 && abs(dy) >= abs(dx) }

    static func canStart(dx: CGFloat, dy: CGFloat, needsHorizontal: Bool) -> Bool {
        !needsHorizontal || (dy == 0 && dx != 0)
    }

    static func direction(dx: CGFloat, dy: CGFloat, phase: LoomEventPhase) -> CGFloat? {
        guard phase == .began || phase == .changed, abs(dx) > abs(dy) else { return nil }
        return dx > 0 ? 1 : -1
    }

    mutating func reset() { state = .idle }

    mutating func consumesMomentum(_ momentum: LoomEventPhase) -> Bool {
        switch state {
        case .tracking: return true
        case .suppressingMomentum:
            if momentum.contains(.ended) || momentum.contains(.cancelled) { state = .idle }
            return true
        case .idle, .waitingForDirection: return false
        }
    }

    mutating func track(_ phase: LoomEventPhase, dx: CGFloat, needsHorizontal: Bool) -> Step? {
        guard case let .tracking(translation, skipsNextChange) = state else { return nil }
        switch phase {
        case .changed:
            let next = skipsNextChange ? translation : translation + dx
            state = .tracking(translation: next, skipsNextChange: false)
            return .update(next)
        case .stationary: return .report
        case .ended, .cancelled:
            let delta = !needsHorizontal && phase == .ended ? dx : 0
            state = needsHorizontal ? .idle : .suppressingMomentum
            return .end(translation: translation + delta, updates: delta != 0, cancelled: !needsHorizontal && phase == .cancelled, consumes: !needsHorizontal)
        default: return .ignore
        }
    }

    mutating func hold(_ held: Held) { state = .waitingForDirection(held) }

    mutating func begin(dx: CGFloat, needsHorizontal: Bool) -> CGFloat? {
        state = .tracking(translation: needsHorizontal ? 0 : dx, skipsNextChange: needsHorizontal)
        return needsHorizontal ? nil : dx
    }

    mutating func release() -> Held? {
        guard case let .waitingForDirection(held) = state else { return nil }
        state = .idle
        return held
    }
}
