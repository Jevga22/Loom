import CLoomBridge
import LoomBridge
import Foundation

public struct LoomPagingState {
    public enum Step: Equatable {
        case none
        case begin(Double)
        case track(Double)
        case cancel
        case release(velocity: Double)
    }

    public static let settleDuration: Double = 0.4
    private var object: LoomBridgeObject?
    package var selectedAtStart: Int?

    public init() {}

    public var isPaging: Bool { object?.use(loom_paging_active) == true }
    public mutating func reset() { self = Self() }

    public static func fingerDelta(scrollingDeltaX: Double, inverted: Bool) -> Double {
        inverted ? scrollingDeltaX : -scrollingDeltaX
    }

    private mutating func handle(_ phase: UInt64, _ momentum: UInt64, _ dx: Double, _ dy: Double, _ time: Double, _ inverted: Bool, _ canBegin: (Double) -> Bool) -> (Bool, Step) {
        guard let storage = object.motion(loom_paging_open) else { return (false, .none) }
        func apply(_ answer: UInt8) -> LoomPagingStep {
            storage.use { loom_paging_handle($0, phase, momentum, dx, dy, time, inverted, answer) }
        }
        var reply = apply(0)
        if reply.kind == 5 { reply = apply(canBegin(reply.delta) ? 1 : 2) }
        let step: Step = switch reply.kind {
        case 1: .begin(reply.delta)
        case 2: .track(reply.delta)
        case 3: .cancel
        case 4: .release(velocity: reply.delta)
        default: .none
        }
        return (reply.consumed, step)
    }

    public mutating func handle(
        momentumActive: Bool,
        momentumEnded: Bool,
        phaseEmpty: Bool,
        phaseBegins: Bool,
        phaseBegan: Bool,
        phaseEnded: Bool,
        phaseCancelled: Bool,
        scrollingDeltaX: Double,
        scrollingDeltaY: Double,
        timestamp: TimeInterval,
        inverted: Bool,
        canBegin: (Double) -> Bool
    ) -> (consumed: Bool, step: Step) {
        let phase: UInt64 = phaseEmpty ? 0 : phaseBegins ? (phaseBegan ? 1 : 32) : phaseCancelled ? 16 : phaseEnded ? 8 : 4
        let momentum: UInt64 = momentumActive ? (momentumEnded ? 8 : 4) : 0
        return handle(phase, momentum, scrollingDeltaX, scrollingDeltaY, timestamp, inverted, canBegin)
    }

    public static func offset(_ offset: Double, adding delta: Double, selected: Int, count: Int, width: Double) -> Double {
        loom_paging_offset(offset, delta, Int64(selected), Int64(count), width)
    }

    public static func neighbor(of selected: Int, offset: Double) -> Int? {
        let next = Int(loom_paging_neighbor(Int64(selected), offset))
        return next == selected ? nil : next
    }

    public static func target(selected: Int, offset: Double, width: Double, velocity: Double) -> Int {
        Int(loom_paging_target(Int64(selected), offset, width, velocity))
    }

    public static func releaseTarget(startedAt: Int?, selected: Int, count: Int, disabled: Bool, offset: Double, width: Double, velocity: Double) -> Int {
        Int(loom_paging_release(Int64(startedAt ?? -1), Int64(selected), Int64(count), disabled, offset, width, velocity))
    }

    package mutating func handle(_ event: LoomInputEvent, inverted: Bool, canBegin: (CGFloat) -> Bool) -> (consumed: Bool, step: Step) {
        handle(UInt64(event.eventPhase.rawValue), UInt64(event.eventMomentum.rawValue), event.scrollingDeltaX, event.scrollingDeltaY, event.timestamp, inverted) { canBegin(CGFloat($0)) }
    }

    package mutating func releaseTarget(selected: Int, count: Int, disabled: Bool, offset: CGFloat, width: CGFloat, velocity: CGFloat) -> Int {
        defer { selectedAtStart = nil }
        return Self.releaseTarget(startedAt: selectedAtStart, selected: selected, count: count, disabled: disabled,
                                  offset: Double(offset), width: Double(width), velocity: Double(velocity))
    }

    package mutating func record(delta: Double, at now: TimeInterval) {
        object.motion(loom_paging_open)?.use { loom_paging_record($0, now, delta) }
    }

    package mutating func finish(selected: Int, count: Int, disabled: Bool, offset: CGFloat, width: CGFloat, at now: TimeInterval) -> Int {
        let speed = object?.use { loom_paging_speed($0, now) } ?? 0
        return releaseTarget(selected: selected, count: count, disabled: disabled, offset: offset, width: width, velocity: speed)
    }
}

extension Optional where Wrapped == LoomBridgeObject {
    mutating func motion(_ open: (UInt64) -> LoomBridgeAnswer) -> LoomBridgeObject? {
        if !isKnownUniquelyReferenced(&self) { self = try? LoomBridgeObject(self?.use(open) ?? open(0)) }
        return self
    }
}
