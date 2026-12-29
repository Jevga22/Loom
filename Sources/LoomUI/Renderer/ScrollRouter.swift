import CLoomBridge

enum ScrollAxis {
    case vertical, horizontal
}

struct ScrollRouter<ID: Equatable> {
    private var state = loom_chain_begin(0.25, false, 0)
    private(set) var ownerID: ID?
    var gestureTimeout: Double { state.timeout }
    var lockedAxis: ScrollAxis? { state.axis == 0 ? nil : state.axis == 1 ? .horizontal : .vertical }
    var lastEventTime: Double? { state.timed ? state.last : nil }

    mutating func reset() { self = Self() }
    mutating func claim(at time: Double) { state = loom_chain_begin(gestureTimeout, true, time) }
    func isLocked(at time: Double) -> Bool { loom_chain_status(state, time) & 1 != 0 }
    mutating func hold(_ id: ID, along axis: ScrollAxis, at time: Double) {
        (state.axis, state.last, state.timed, ownerID) = (axis == .horizontal ? 1 : 2, time, true, id)
    }

    mutating func route(_ rows: inout [LoomChainTarget], dx: Double, dy: Double, precise: Bool, time: Double, id: (Int) -> ID) -> LoomChainResult {
        state.owner = ownerID.map { held in rows.indices.first { id($0) == held } ?? rows.count } ?? -1
        let result = loom_chain_route(state, &rows, rows.count, dx, dy, precise, time)
        state = result.next
        ownerID = rows.indices.contains(state.owner) ? id(state.owner) : nil
        return result
    }
}
