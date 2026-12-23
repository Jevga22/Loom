import Foundation
import LoomCoreAnimation

struct InfiniteProgressRing: Equatable {
    let center: CGPoint
    let radius: CGFloat
    let lineWidth: CGFloat

    init(size: CGSize, style: InfiniteProgressMotion.Style) {
        lineWidth = style.lineWidth ?? max(1.6, 2.25 * (size.width / 50))
        let margin: CGFloat = style.lineWidth == nil ? 5 : 0
        center = CGPoint(x: size.width / 2, y: size.height / 2)
        radius = max(0, (size.width - lineWidth - margin - style.inset) / 2)
    }
}

struct InfiniteProgressTrack: Equatable {
    enum Property: String { case strokeStart, strokeEnd, rotation = "transform.rotation.z" }
    enum Rest { case none, before, after }

    let property: Property
    let from: CGFloat
    let to: CGFloat
    var begin = 0.0
    let duration: Double
    var rest = Rest.none

    static let turn = Self(property: .rotation, from: .pi + 0.58, to: 3 * .pi + 0.58, duration: 1.5)
    static let grow = Self(property: .strokeEnd, from: 0, to: 1, duration: 1.25, rest: .after)
    static let shrink = Self(property: .strokeStart, from: 0, to: 1, begin: grow.duration, duration: 1.25, rest: .before)
    static let cycle = shrink.begin + shrink.duration
}

struct InfiniteProgressMotion {
    struct Style: Equatable {
        var progress: CGFloat?
        var lineWidth: CGFloat?
        var inset: CGFloat = 0

        init() {}

        init(progress: Double?, lineWidth: CGFloat?, inset: CGFloat) {
            self.progress = progress.map { CGFloat(max(0, min(1, $0))) }
            self.lineWidth = lineWidth
            self.inset = inset
        }
    }

    struct Sweep: Equatable {
        let from: CGFloat
        let to: CGFloat
        let begin: Double
        let duration: Double

        init(from: CGFloat, to: CGFloat, begin: Double) {
            self.from = from
            self.to = to
            self.begin = begin
            let growth = max(0, to - from)
            duration = 0.2 + (growth > 0.25 ? Double(min(0.45, 0.45 * ((growth - 0.25) * 5))) : 0)
        }

        func value(at time: Double) -> CGFloat {
            let t = min(1, max(0, (time - begin) / duration))
            return from + (to - from) * CGFloat(LoomAnimationTiming.bezier(0.42, 0, 0.58, 1, t))
        }
    }

    enum Change: Equatable { case none, started, updated }

    private(set) var style = Style()
    private(set) var isStarted = false
    private(set) var sweep: Sweep?

    mutating func apply(_ next: Style) -> Change {
        guard !isStarted || next != style else { return .none }
        defer { isStarted = true }
        style = next
        return isStarted ? .updated : .started
    }

    mutating func sweep(at time: Double, moving: Bool) -> Sweep? {
        let shown = sweep.map { moving ? $0.value(at: time) : $0.to } ?? 0
        sweep = style.progress.map { Sweep(from: shown, to: $0, begin: time) }
        return sweep
    }
}
