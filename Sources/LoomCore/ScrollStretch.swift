import CLoomBridge
import LoomBridge
import Foundation

public struct LoomScrollStretch {
    public struct Track: Equatable {
        let furthest: CGFloat, length: CGFloat, start: Bool, end: Bool
        package var edges: LoomScrollEdges { .init(limit: furthest, length: length, top: start, bottom: end) }

        init(furthest: CGFloat, length: CGFloat, start: Bool, end: Bool) {
            (self.furthest, self.length, self.start, self.end) = (furthest, length, start, end)
        }

        public init(_ scroll: Element, bounces: Bool = true) {
            let isStrip = scroll.kind == .hscroll, elastic = isStrip ? scroll.style.stripElastic : scroll.style.elastic, mirrored = isStrip && scroll.rightToLeft
            self.init(furthest: scroll.furthestScrollOffset, length: isStrip ? scroll.frame.width : scroll.frame.height,
                      start: bounces && (mirrored ? elastic.bottom : elastic.top), end: bounces && (mirrored ? elastic.top : elastic.bottom))
        }
    }

    private var rust: LoomBridgeObject?

    @discardableResult
    private mutating func advance(_ action: UInt8, _ track: Track, _ offset: CGFloat, _ delta: CGFloat, _ scale: CGFloat, _ now: Double, event: LoomInputEvent? = nil) -> CGFloat {
        let tick = LoomStretchTick(track: track.edges, offset: offset, delta: delta, scale: scale, now: now, timestamp: event?.timestamp ?? 0, phase: UInt64(event?.eventPhase.rawValue ?? 0), action: action)
        let step = withExtendedLifetime(rust) { loom_stretch_advance(rust?.id ?? 0, tick) }
        rust = try? LoomBridgeObject(step.state)
        return step.offset
    }

    public init() {}

    public var isSettling: Bool { rust?.use { loom_stretch_settling($0) } ?? false }

    package mutating func reset() { self = LoomScrollStretch() }

    package mutating func offset(after event: LoomInputEvent, from offset: CGFloat, along track: Track, scale: CGFloat, at now: Double) -> CGFloat {
        return advance(0, track, offset, event.scrollingDeltaX, scale, now, event: event)
    }

    package mutating func release(from offset: CGFloat, along track: Track, scale: CGFloat, at now: Double) {
        advance(2, track, offset, 0, scale, now)
    }

    public mutating func follow(_ track: Track, stretched: CGFloat) {
        advance(4, track, 0, stretched, 1, 0)
    }

    public mutating func settledOffset(at now: Double) -> CGFloat? {
        let y = advance(5, Track(furthest: 0, length: 0, start: false, end: false), 0, 0, 1, now)
        return y.isNaN ? nil : y
    }

    public mutating func settledOffset(of element: Element, at now: Double) -> CGFloat? {
        follow(.init(element), stretched: element.overscroll)
        return settledOffset(at: now)
    }
}

public extension Element {
    var overscrollY: CGFloat { scrollOffset.y - min(max(0, scrollOffset.y), maxScrollOffset) }
}
