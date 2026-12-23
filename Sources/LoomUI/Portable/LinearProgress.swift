import Foundation
import LoomCore

struct LoomLinearOptions: Equatable {
    enum Align { case bottom, center, top }

    var align: Align = .bottom
    var round = false
    var radius: CGFloat?
    var minimum = false
    var fetching: CGFloat = 0
    var fetchingColor: Value = .null
    var ranges: [Range<CGFloat>] = []
    var preview: CGFloat?
    var previewColor: Value = .null
    var scrubber = ""
    var live = true
    var scrubUsesControlWidth = false

    struct Playback: Equatable {
        var duration: Double
        var begin: Double?
        var offset: Double
        var speed: Float
        var seek: Int?
    }

    init(_ v: Value) {
        guard case let .record(r) = v else { return }
        for (k, value) in r {
            switch k {
            case "align":
                switch value.text {
                case "center": align = .center
                case "top": align = .top
                default: align = .bottom
                }
            case "round": round = value.isTruthy
            case "radius": radius = value.asDouble.map { CGFloat($0) }
            case "minimum": minimum = value.isTruthy
            case "fetching": fetching = value.asDouble.map { CGFloat($0) } ?? 0
            case "fetchingColor": fetchingColor = value
            case "preview": preview = value.asDouble.map { CGFloat($0) }
            case "previewColor": previewColor = value
            case "scrubber": scrubber = value.text
            case "live": live = value.isTruthy
            case "scrubUsesControlWidth": scrubUsesControlWidth = value.isTruthy
            case "ranges":
                ranges = (value.asList ?? []).compactMap { item in
                    guard let pair = item.asList, pair.count == 2, let a = pair[0].asDouble, let b = pair[1].asDouble, a <= b else { return nil }
                    return CGFloat(a)..<CGFloat(b)
                }
            default: break
            }
        }
    }

    private static let durationField = LoomFieldSite.make("duration")
    private static let beginField = LoomFieldSite.make("begin")
    private static let offsetField = LoomFieldSite.make("offset")
    private static let speedField = LoomFieldSite.make("speed")
    private static let seekField = LoomFieldSite.make("seek")

    static func playback(_ v: Value) -> Playback? {
        guard case let .record(p) = v, let duration = durationField.read(p).asDouble else { return nil }
        return Playback(duration: duration, begin: beginField.read(p).asDouble, offset: offsetField.read(p).asDouble ?? 0, speed: Float(speedField.read(p).asDouble ?? 1), seek: seekField.read(p).asDouble.flatMap { Int(exactly: $0.rounded(.towardZero)) })
    }
}

struct LoomLinearGeometry {
    var options = LoomLinearOptions(.null)
    var height: CGFloat = 4
    var insets = Insets()

    static func floor(_ v: CGFloat, _ scale: CGFloat) -> CGFloat {
        let s = max(1, scale)
        return (v * s).rounded(.down) / s
    }

    private static func unit(_ v: CGFloat) -> CGFloat { min(max(v.isNaN ? 0 : v, 0), 1) }

    var radius: CGFloat { options.round ? height / 2 : 0 }
    var progressRadius: CGFloat { options.radius ?? radius }

    func container(in bounds: CGRect, scale: CGFloat) -> CGRect {
        let w = bounds.width - insets.leading - insets.trailing
        switch options.align {
        case .bottom: return CGRect(x: insets.leading, y: bounds.height - height, width: w, height: height)
        case .top: return CGRect(x: insets.leading, y: 0, width: w, height: height)
        case .center: return CGRect(x: insets.leading, y: Self.floor((bounds.height - height) / 2, scale), width: w, height: height)
        }
    }

    func fraction(atX x: CGFloat, bounds: CGRect, scale: CGFloat) -> CGFloat {
        let c = container(in: bounds, scale: scale)
        guard c.width > 0 else { return 0 }
        return min(max(max(x - c.minX, 0) / c.width, 0), 1)
    }

    func scrubFraction(atX x: CGFloat, bounds: CGRect, scale: CGFloat) -> Double {
        guard options.scrubUsesControlWidth else { return Double(Float(fraction(atX: x, bounds: bounds, scale: scale))) }
        guard bounds.width > 0 else { return 0 }
        return Double(min(max((x - bounds.minX) / bounds.width, 0), 1))
    }

    func progress(at value: CGFloat, in container: CGRect, scale: CGFloat) -> CGRect {
        CGRect(x: 0, y: 0, width: Self.floor(max(container.width * value, options.minimum ? height : 0), scale), height: height)
    }

    func fetching(in container: CGRect, scale: CGFloat) -> CGRect {
        CGRect(x: 0, y: 0, width: max(0, Self.floor(container.width * options.fetching, scale)), height: max(0, height))
    }

    func visibleRanges(at value: CGFloat) -> [Range<CGFloat>] {
        var count = 0
        for r in options.ranges where r.contains(value) { count += 1 }
        return count == options.ranges.count ? options.ranges : options.ranges.filter { $0.contains(value) }
    }

    func frame(of range: Range<CGFloat>, in container: CGRect, scale: CGFloat) -> CGRect {
        CGRect(x: range.lowerBound * container.width, y: Self.floor((container.height - height) / 2, scale), width: (range.upperBound - range.lowerBound) * container.width, height: height)
    }

    func preview(at value: CGFloat, in container: CGRect, scale: CGFloat) -> (frame: CGRect, hidden: Bool)? {
        guard let preview = options.preview else { return nil }
        let p = Self.unit(preview)
        return (CGRect(x: 0, y: 0, width: Self.floor(container.width * p, scale), height: height), p <= Self.unit(value))
    }

    func scrubber(size: CGSize, progressWidth: CGFloat, in container: CGRect, bounds: CGRect, scale: CGFloat) -> CGRect {
        let x = max(0, min(container.minX + progressWidth - size.width / 2, container.maxX - size.width))
        return CGRect(origin: CGPoint(x: x, y: Self.floor((bounds.height - size.height) / 2, scale)), size: size)
    }

    func keepsPlaybackLayout(from a: CGFloat, to b: CGFloat) -> Bool {
        for r in options.ranges where r.contains(a) != r.contains(b) { return false }
        guard let preview = options.preview else { return true }
        let p = Self.unit(preview)
        return (p <= Self.unit(a)) == (p <= Self.unit(b))
    }
}

struct LoomLinearPlayback {
    enum Step: Equatable {
        case keep
        case finish
        case start(LoomLinearOptions.Playback)
    }

    private struct Applied {
        let seek: Int?
        let duration: Double
        let begin: Double
        let offset: Double
        let speed: Float
        let width: CGFloat
        let scrubber: CGRect

        var end: Double { begin + (duration - offset) / Double(speed) }

        func continues(_ b: Applied) -> Bool {
            seek == b.seek && speed == b.speed && duration == b.duration && width == b.width && scrubber == b.scrubber
                && abs((offset - b.offset) + (b.begin - begin) * Double(speed)) < 0.2
        }
    }

    private var applied: Applied?
    private(set) var source: LoomLinearOptions.Playback?
    private var startedAt: Double?

    var isPlaying: Bool { applied != nil }

    mutating func reposition() { applied = nil }

    func isRunning(at t: Double) -> Bool {
        guard let a = applied else { return false }
        return a.speed <= 0 || t < a.end
    }

    mutating func apply(_ p: LoomLinearOptions.Playback, at t: Double, width: CGFloat, scrubber: CGRect, attached: Bool) -> Step {
        if source == p, attached { return .keep }
        var run = p
        if p.begin == nil { run.begin = source == p ? startedAt : nil }
        source = p
        let next = Applied(seek: p.seek, duration: p.duration, begin: run.begin ?? t, offset: run.offset, speed: p.speed, width: width, scrubber: scrubber)
        startedAt = next.begin
        if let a = applied, attached, a.continues(next) { return .keep }
        if next.speed > 0, t >= next.end {
            applied = nil
            return .finish
        }
        applied = next
        return .start(run)
    }
}
