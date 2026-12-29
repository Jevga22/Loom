import CLoomBridge
import Foundation
import LoomBridge
import LoomGeometry

public struct LoomSectionPages: Equatable, Sendable {
    public enum Placement: UInt8, Sendable {
        case detached, parked, page
    }

    private var state: LoomBridgeObject
    private var summary: LoomSectionsSummary { state.use(loom_sections_summary) }

    public init(count: Int, selected: Int) {
        state = Self.keep(loom_sections_open(count, selected))
    }

    private static func keep(_ answer: LoomBridgeAnswer) -> LoomBridgeObject {
        guard let model = try? LoomBridgeObject(answer) else { preconditionFailure() }
        return model
    }

    private mutating func change<R>(_ operation: (UInt64) -> R) -> R {
        if !isKnownUniquelyReferenced(&state) { state = Self.keep(state.use(loom_sections_copy)) }
        return state.use(operation)
    }

    public static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.state.use { a in rhs.state.use { loom_sections_equal(a, $0) } }
    }

    public var count: Int { summary.count }
    public var selected: Int { summary.selected }
    public var generation: Int { summary.generation }
    public var offset: CGFloat { summary.offset }
    public var order: [Int] { indices(0) }
    public var others: [Int] { indices(1) }
    public var distant: [Int] { indices(2) }

    private func indices(_ distance: Int) -> [Int] {
        let count = summary.attached
        var order = [Int](repeating: 0, count: count)
        let used = state.use { loom_sections_order($0, distance, &order, count) }
        order.removeLast(count - used)
        return order
    }

    public func contains(_ index: Int) -> Bool { state.use { loom_sections_contains($0, index) } }
    public func isAttached(_ index: Int) -> Bool { placement(of: index) != .detached }
    public func placement(of index: Int) -> Placement {
        Placement(rawValue: state.use { loom_sections_placement($0, index) }) ?? .detached
    }

    public func frame(of index: Int, size: CGSize, rightToLeft: Bool) -> CGRect {
        let x = state.use { loom_sections_x($0, index, size.width, rightToLeft) }
        return CGRect(origin: CGPoint(x: x, y: 0), size: size)
    }

    public func position(width: CGFloat) -> CGFloat { state.use { loom_sections_position($0, width) } }
    public func neighbor(towards delta: CGFloat) -> Int? { Self.page(state.use { loom_sections_neighbor($0, delta) }) }
    public func target(width: CGFloat, velocity: CGFloat) -> Int { state.use { loom_sections_target($0, width, velocity) } }
    private static func page(_ index: Int) -> Int? { index < 0 ? nil : index }

    public func slot(_ index: Int) -> String {
        String(decoding: (try? state.use { loom_sections_slot($0, index) }.bytes()) ?? [], as: UTF8.self)
    }

    public func index(ofSlot name: String) -> Int? {
        let bytes = Array(name.utf8)
        return Self.page(state.use { loom_sections_index($0, bytes, bytes.count) })
    }

    public mutating func replaceContent(at index: Int) { change { loom_sections_replace($0, index) } }
    public mutating func attach(_ index: Int, parked: Bool) { change { loom_sections_attach($0, index, parked) } }
    public mutating func detach(_ index: Int) { change { loom_sections_detach($0, index) } }
    public mutating func interrupt() { change(loom_sections_interrupt) }
    public mutating func beginSettle() -> Int { change(loom_sections_settle) }
    public mutating func catchSettle(at shown: CGFloat?, rightToLeft: Bool) {
        change { loom_sections_catch($0, shown ?? 0, shown != nil, rightToLeft) }
    }
    public mutating func select(_ index: Int) -> Bool { change { loom_sections_select($0, index) } }
    public mutating func center() { change(loom_sections_center) }
    public mutating func restart(count: Int, selected: Int) { change { loom_sections_restart($0, count, selected) } }
    public mutating func track(_ delta: CGFloat, width: CGFloat) -> Int? {
        Self.page(change { loom_sections_track($0, delta, width) })
    }

    public static func mounts(_ mounted: [Bool]) -> [(page: Int, above: Int)] {
        var stack = mounted.map { $0 ? 1 : 0 }
        loom_sections_mounts(&stack, mounted.count)
        return stack.enumerated().compactMap { i, above in above < 0 ? nil : (i, above) }
    }
}
