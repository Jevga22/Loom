import Foundation
import LoomCore

struct FireTimerPlayback {
    struct Emitter {
        let angle: CGFloat
        let paused: Bool
        let duration: Double?
    }

    let active: Bool
    let running: Bool
    let moving: Bool
    let emitter: Emitter?

    init(remaining: Double, timeout: Double, counting: Bool, visible: Bool, paused: Bool, hasEmitter: Bool) {
        let ticking = counting && remaining > 0
        active = visible && ticking
        running = active && !paused
        moving = running && !FireTimerTiming.holds(remaining, timeout: timeout)
        if ticking, moving || hasEmitter {
            let angle = FireTimerTiming.angle(FireTimerTiming.share(remaining, timeout: timeout))
            emitter = Emitter(angle: angle, paused: paused, duration: moving ? remaining : nil)
        } else {
            emitter = nil
        }
    }
}

enum FireTimerPaintStep: Equatable {
    case none, queue
    case draw(shared: Bool)
}

struct FireTimerPaintChange: Equatable {
    let shape: Bool
    let color: Bool
}

struct FireTimerPaintState<Color> {
    private(set) var generation = 0
    private(set) var share: CGFloat?
    private(set) var color: Color?
    private(set) var draws = 0
    private(set) var wakesAt: Double?
    private let same: (Color, Color) -> Bool

    init(same: @escaping (Color, Color) -> Bool) {
        self.same = same
    }

    var isArmed: Bool { wakesAt != nil }

    mutating func stop() {
        generation += 1
        disarm()
        share = nil
        color = nil
    }

    mutating func run(share next: CGFloat, color nextColor: Color, keepsShape: Bool, keepsSpace: Bool, running: Bool, live: Bool) -> FireTimerPaintStep {
        generation += 1
        if !keepsShape { share = nil }
        if !keepsSpace { color = nil }
        guard let share else { return .draw(shared: !running) }
        guard share != next || !matches(nextColor) else { return .none }
        return live ? .queue : .draw(shared: false)
    }

    mutating func retime(color next: Color) -> Bool {
        generation += 1
        return !matches(next)
    }

    mutating func arm(at time: Double) -> Bool {
        if let wakesAt, wakesAt <= time { return false }
        wakesAt = time
        return true
    }

    mutating func disarm() {
        wakesAt = nil
    }

    mutating func fire() -> Int? {
        guard isArmed else { return nil }
        disarm()
        return generation
    }

    func change(share next: CGFloat, color nextColor: Color, generation: Int) -> FireTimerPaintChange? {
        guard generation == self.generation else { return nil }
        let change = FireTimerPaintChange(shape: share != next, color: !matches(nextColor))
        return change.shape || change.color ? change : nil
    }

    mutating func commit(_ change: FireTimerPaintChange, share next: CGFloat, color nextColor: Color, generation: Int) -> Bool {
        guard generation == self.generation else { return false }
        if change.shape {
            share = next
            draws += 1
        }
        if change.color { color = nextColor }
        return true
    }

    private func matches(_ next: Color) -> Bool {
        color.map { same($0, next) } ?? false
    }
}

extension FireTimerTiming {
    static func holds(_ remaining: Double, timeout: Double) -> Bool {
        remaining - 0.99 * timeout > 0.01
    }

    static func holdEnds(from remaining: Double, to left: Double, timeout: Double) -> Bool {
        holds(remaining, timeout: timeout) && left - 0.99 * timeout <= 0.01
    }

    static func sameShade(_ first: [CGFloat], _ second: [CGFloat]) -> Bool {
        zip(first, second).allSatisfy { ($0 * 255).rounded() == ($1 * 255).rounded() }
    }
}
