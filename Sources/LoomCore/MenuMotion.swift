import Foundation

public struct LoomMenuMotion: Equatable {
    public var show: Double?
    public var hide: Double?

    package let reveal: LoomMenuReveal

    public init(show: Double?, hide: Double?, reveal: Value? = nil) {
        self.show = show.map { max(0, $0) }
        self.hide = hide.map { max(0, $0) }
        self.reveal = LoomMenuReveal(reveal)
    }
}

private struct LoomMenuBubbleSpring {
    let omega: Double
    let damping: Double

    static let open = LoomMenuBubbleSpring(omega: 24.5, damping: 0.84)

    func remaining(at time: Double) -> CGFloat {
        if damping < 1 {
            let dampedOmega = omega * (1 - damping * damping).squareRoot()
            return CGFloat(exp(-damping * omega * time) * (cos(dampedOmega * time) + damping * omega / dampedOmega * sin(dampedOmega * time)))
        }
        return CGFloat((1 + omega * time) * exp(-omega * time))
    }

    var settlingTime: Double {
        let step = 1.0 / 120.0
        let maximum = 0.7
        var time = maximum
        while time > 0, abs(remaining(at: time)) <= 0.002 {
            time -= step
        }
        return min(maximum, max(0.2, time + step))
    }
}

package struct LoomMenuBubble {
    package struct Frame {
        package let fraction: Double
        package let scale: CGFloat
        package let opacity: CGFloat
        package let radius: CGFloat
    }

    package let frames: [Frame]
    package let morphsCorner: Bool

    package init(fromScale: CGFloat, restingRadius: CGFloat, size: CGSize) {
        let pillRadius = max(restingRadius, floor(min(size.width, size.height) / 2))
        let openness = Self.openness
        morphsCorner = pillRadius > restingRadius
        frames = openness.enumerated().map { index, open in
            Frame(fraction: Double(index) / Double(openness.count - 1), scale: fromScale + (1 - fromScale) * open,
                  opacity: Self.opacity(open), radius: pillRadius + (restingRadius - pillRadius) * open)
        }
    }

    package static let duration = LoomMenuBubbleSpring.open.settlingTime

    package static let openness: [CGFloat] = {
        let spring = LoomMenuBubbleSpring.open
        let count = max(2, Int(ceil(duration * 120)) + 1)
        return (0 ..< count).map { index in
            index == count - 1 ? 1 : 1 - spring.remaining(at: Double(index) / Double(count - 1) * duration)
        }
    }()

    package static func opacity(_ openness: CGFloat) -> CGFloat {
        let t = max(0, min(1, openness / 0.35))
        return t * t * (3 - 2 * t)
    }
}

package struct LoomMenuReveal: Equatable {
    private let samples: [[Double]]
    package let band: Double

    package init(_ reveal: Value?) {
        if case let .record(plan)? = reveal, case let .list(frames)? = plan["frames"], (2...120).contains(frames.count),
           let height = plan["band"]?.asFiniteDouble, (0...1).contains(height) {
            let values = frames.compactMap { frame -> [Double]? in
                guard case let .list(row) = frame, row.count == 4 else { return nil }
                let numbers = row.compactMap(\.asFiniteDouble)
                guard numbers.count == 4, numbers.allSatisfy({ (0...1).contains($0) }) else { return nil }
                return numbers
            }
            if values.count == frames.count, values.last == [1, 1, 1, 1] {
                samples = values
                band = height
                return
            }
        }
        samples = []
        band = 0
    }

    package struct Plan {
        package let fractions: [Double]
        package let rects: [CGRect]
        package let opacities: [Double]
        package let fade: (starts: [CGPoint], ends: [CGPoint])?
    }

    package func plan(anchor: CGPoint, shape: CGRect, duration: Double) -> Plan? {
        guard duration > 0, shape.width > 0, shape.height > 0 else { return nil }
        let leading = anchor.x <= shape.midX
        let upper = anchor.y <= shape.midY
        let count = frameCount(duration: duration)
        let frames = (0 ..< count).map { frame(at: $0, count: count, shape: shape, leading: leading, upper: upper) }
        let fades = band > 0 ? (0 ..< count).map { fade(at: $0, upper: upper) } : []
        return Plan(fractions: frames.map { $0.fraction }, rects: frames.map { $0.rect }, opacities: frames.map { $0.opacity },
                    fade: fades.isEmpty ? nil : (fades.map { $0.start }, fades.map { $0.end }))
    }

    package func frameCount(duration: Double) -> Int {
        samples.isEmpty ? max(2, Int(ceil(duration * 120)) + 1) : samples.count
    }

    package func frame(at index: Int, count: Int, shape: CGRect, leading: Bool, upper: Bool) -> (fraction: Double, rect: CGRect, opacity: Double) {
        let fraction = Double(index) / Double(count - 1)
        let sample = samples.isEmpty ? nil : samples[index]
        let width = shape.width * CGFloat(sample?[0] ?? (0.5 + 0.5 * Self.unfold(fraction, within: 0.6)))
        let height = shape.height * CGFloat(sample?[1] ?? (0.3 + 0.7 * Self.unfold(fraction, within: 0.9)))
        let rect = CGRect(x: leading ? shape.minX : shape.maxX - width, y: upper ? shape.minY : shape.maxY - height,
                          width: width, height: height)
        return (fraction, rect, sample?[2] ?? Self.unfold(fraction, within: 0.3))
    }

    package func fade(at index: Int, upper: Bool) -> (start: CGPoint, end: CGPoint) {
        let position = samples[index][3]
        let start = upper ? position : 1 - position
        return (CGPoint(x: 0.5, y: start), CGPoint(x: 0.5, y: upper ? start + band : start - band))
    }

    package static func unfold(_ fraction: Double, within share: Double) -> Double {
        guard fraction < share else { return 1 }
        let t = fraction / share - 1
        return (1 - t * t).squareRoot()
    }
}
