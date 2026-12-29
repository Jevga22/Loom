import CLoomBridge
import Foundation
import LoomBridge

public struct LoomSwipeSamples {
    private static let reportShape = LoomShape.of(sorted: ["phase", "progress", "translation", "velocity"])

    private var driver: LoomBridgeObject?
    var history: LoomSwipeHistory { loom_swipe_history(driver?.id ?? 0, 0) }

    public init() {}

    init?(_ value: Value) {
        guard case let .list(items) = value else { return nil }
        let fields = items.compactMap(\.asDouble)
        guard fields.count == items.count, let object = try? LoomBridgeObject(loom_swipe_samples(0, fields, fields.count)) else { return nil }
        driver = object
    }

    var value: Value {
        var fields = Array(repeating: 0.0, count: count * 2)
        guard !fields.isEmpty, loom_swipe_samples_copy(driver?.id ?? 0, &fields, fields.count) else { return .list([]) }
        return .list(fields.map(Value.double))
    }

    mutating func writing() -> UInt64 {
        if !isKnownUniquelyReferenced(&driver) { driver = try? LoomBridgeObject(loom_swipe_samples(driver?.id ?? 0, nil, 0)) }
        return driver?.id ?? 0
    }

    package var count: Int { history.count }
    public var translation: CGFloat { history.translation }

    public var lastInterval: TimeInterval? {
        let h = history
        return h.count < 2 ? nil : h.interval
    }

    public mutating func add(_ translation: CGFloat, at time: TimeInterval) {
        loom_swipe_samples_add(writing(), translation, time)
    }

    public func velocity(at time: TimeInterval) -> CGFloat { loom_swipe_history(driver?.id ?? 0, time).velocity }

    public static func report(phase: String, translation: CGFloat, velocity: CGFloat, width: CGFloat, rightToLeft: Bool) -> Value {
        let r = loom_swipe_report(translation, velocity, width, rightToLeft)
        return report([.string(phase), .double(r.progress), .double(r.translation), .double(r.velocity)])
    }

    static func report(_ values: [Value]) -> Value { .record(LoomRecord(shape: reportShape, values: values)) }
}

package final class LoomSwipeDragSession {
    package typealias Perform = (Int32, Element, [Value]) -> Void
    private let width: CGFloat
    private let element: () -> Element?
    private var samples = LoomSwipeSamples()

    package init(width: CGFloat, samples: LoomSwipeSamples = LoomSwipeSamples(), element: @escaping () -> Element?) {
        self.width = width
        self.samples = samples
        self.element = element
    }

    package func begin(at time: TimeInterval, perform: Perform) {
        samples.add(0, at: time)
        emit("began", 0, 0, perform)
    }

    package func move(_ distance: CGFloat, relative: Bool = false, velocity: CGFloat? = nil, at time: TimeInterval, perform: Perform) {
        samples.add(relative ? samples.translation + distance : distance, at: time)
        emit("changed", samples.translation, velocity ?? samples.velocity(at: time), perform)
    }

    package func finish(translation: CGFloat? = nil, velocity: CGFloat? = nil, cancelled: Bool, at time: TimeInterval, perform: Perform) {
        emit(cancelled ? "cancelled" : "ended", translation ?? samples.translation, velocity ?? samples.velocity(at: time), perform)
    }

    private func emit(_ phase: String, _ translation: CGFloat, _ velocity: CGFloat, _ perform: Perform) {
        guard let e = element(), let action = e.style.onReveal else { return }
        let report = LoomSwipeSamples.report(phase: phase, translation: translation, velocity: velocity, width: width, rightToLeft: e.rightToLeft)
        perform(action, e, [report])
    }
}
