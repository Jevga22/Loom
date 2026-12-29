import CLoomBridge
import Foundation

public struct TextRollSpec: Equatable, Sendable {
    public var pending = false
    public var at: Double = 0
    public var duration: Double = 0.42
    public var delay: Double = 0
    public var turns = 2
    public var curve = LoomTiming.bezier(0.25, 0, 0.2, 1)

    public init?(_ v: Value) {
        guard case let .record(r) = v else { return nil }
        pending = r["pending"]?.isTruthy ?? false
        if let a = r["at"]?.asDouble, a.isFinite, a > 0 { at = a }
        if let d = r["duration"]?.asDouble, d.isFinite { duration = max(0, min(10, d)) }
        if let d = r["delay"]?.asDouble, d.isFinite { delay = max(0, min(10, d)) }
        if let t = r["turns"]?.asDouble, t.isFinite { turns = Int(max(0, min(5, t))) }
        if let c = LoomTiming.parse(r["curve"]) { curve = c }
    }
}

public struct TextRollPlayback {
    public enum Phase: Equatable {
        case text
        case pending
        case waiting
        case rolling(Double)
    }

    public enum Trigger: Equatable {
        case text, pending, keep, play(start: Double)
    }

    private var played = 0.0
    private var run: (start: Double, end: Double, duration: Double, curve: LoomTimingCurve)?

    public init() {}
    public mutating func stop() { run = nil }
    public mutating func reset() { (played, run) = (0, nil) }

    public mutating func trigger(_ spec: TextRollSpec?, media: Double) -> Trigger {
        guard let spec, !spec.pending, spec.at > 0 else {
            run = nil
            return spec?.pending == true ? .pending : .text
        }
        guard spec.at != played else { return .keep }
        played = spec.at
        let start = spec.at + spec.delay
        if start + spec.duration > media { return .play(start: start) }
        run = nil
        return .text
    }

    public mutating func phase(_ spec: TextRollSpec?, at now: Double, media: Double, on clock: (Double) -> Double) -> Phase {
        switch trigger(spec, media: media) {
        case .text: return .text
        case .pending: return .pending
        case let .play(raw):
            if let spec {
                let start = clock(raw)
                run = (start, start + spec.duration, spec.duration, LoomTimingCurve(spec.curve))
            }
        case .keep: break
        }
        guard let run, now < run.end else { return .text }
        return now < run.start ? .waiting : .rolling(run.curve.value(at: (now - run.start) / run.duration))
    }
}

public enum TextRollModel {
    public struct Digit: Equatable, Sendable {
        public let value: Int
        public let byte: Int
        public let unit: Int
    }

    public struct Plan {
        public let digits: [(digit: Digit, steps: Int)]
        public let still: [(bytes: Range<Int>, units: Range<Int>)]
    }

    public struct MorphSample: Equatable, Sendable {
        public let offsetY: Double
        public let scale: Double
        public let opacity: Float
    }

    public static let maxDigits = loom_roll_limit()

    public static func morph(_ distance: Double, height: Double) -> MorphSample {
        let pose = loom_roll_pose(distance, height)
        return MorphSample(offsetY: pose.offset, scale: pose.scale, opacity: pose.opacity)
    }

    private static func scan(_ text: String, _ pictures: [Range<Int>], _ units: [Range<Int>], _ turns: Int, _ limit: Int) -> ArraySlice<LoomRollDigit> {
        let ranges = (pictures + units).map { LoomRollRange(start: $0.lowerBound, end: $0.upperBound) }
        var output = Array(repeating: LoomRollDigit(), count: min(text.utf8.count, limit) + 1)
        let count = loom_roll_digits(text, text.utf8.count, ranges, pictures.count, units.count, turns, &output, output.count)
        return output[...count]
    }

    public static func digits(in text: String, outside pictures: [Range<Int>] = [], outsideUnits: [Range<Int>] = []) -> [Digit] {
        scan(text, pictures, outsideUnits, 0, .max).dropLast().map { Digit(value: $0.value, byte: $0.byte, unit: $0.unit) }
    }

    public static func digitSteps(digits: [Int], turns: Int) -> [Int] {
        var output = digits
        loom_roll_steps(&output, output.count, turns)
        return output
    }

    public static func plan(in text: String, outside pictures: [Range<Int>] = [], outsideUnits: [Range<Int>] = [], turns: Int) -> Plan? {
        let rows = scan(text, pictures, outsideUnits, turns, maxDigits)
        guard rows.count > 1 else { return nil }
        var still: [(bytes: Range<Int>, units: Range<Int>)] = [], byte = 0, unit = 0
        for row in rows {
            if byte < row.byte { still.append((byte..<row.byte, unit..<row.unit)) }
            (byte, unit) = (row.byte + 1, row.unit + 1)
        }
        let digits = rows.dropLast().map { (Digit(value: $0.value, byte: $0.byte, unit: $0.unit), $0.steps) }
        return Plan(digits: digits, still: still)
    }

    public static func visibleSteps(at progress: Double, steps: Int) -> ClosedRange<Int> {
        let shown = loom_roll_visible(steps, progress)
        return shown.first...shown.last
    }

    public static func sampleCount(duration: Double) -> Int { loom_roll_samples(duration) }

    public static func progressSamples(duration: Double, curve: LoomTiming) -> [Double] {
        let timing = LoomTimingCurve(curve)
        var progress = Array(repeating: 0.0, count: sampleCount(duration: duration) + 1)
        loom_roll_progress(timing.x1, timing.y1, timing.x2, timing.y2, &progress, progress.count)
        return progress
    }
}
