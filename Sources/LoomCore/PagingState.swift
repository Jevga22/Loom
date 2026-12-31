import CLoomBridge
import LoomBridge
import Foundation

package struct LoomPagingState {
    package enum Step: Equatable {
        case none
        case begin(Double)
        case track(Double)
        case cancel
        case release(velocity: Double, target: Int)
    }

    package static let settleDuration: Double = 0.4
    private var object: LoomBridgeObject?
    package private(set) var isPaging = false

    package init() {}
    package mutating func reset() { self = Self() }

    private mutating func motion() -> LoomBridgeObject? {
        if !isKnownUniquelyReferenced(&object) { object = try? LoomBridgeObject(object?.use(loom_paging_open) ?? loom_paging_open(0)) }
        return object
    }

    package mutating func handle(_ event: LoomInputEvent, inverted: Bool, pager: Element? = nil, canBegin: (CGFloat) -> Bool) -> (consumed: Bool, step: Step) {
        guard let storage = motion() else { isPaging = false; return (false, .none) }
        let phase = event.eventPhase, momentum = event.eventMomentum
        let dx = event.scrollingDeltaX, dy = event.scrollingDeltaY, time = event.timestamp
        func apply(_ answer: UInt8) -> LoomPagingStep {
            var frame = LoomPagingFrame()
            if let pager {
                if answer == 1 { frame.selected = Int64(pager.selectedPage) }
                else if phase.contains(.ended), isPaging { frame = LoomPagingFrame(pager, width: pager.pageWidth) }
            }
            return storage.use { loom_paging_handle($0, UInt64(phase.rawValue), UInt64(momentum.rawValue), dx, dy, time, inverted, answer, frame) }
        }
        var reply = apply(0)
        if reply.kind == 5 { reply = apply(canBegin(reply.delta) ? 1 : 2) }
        isPaging = reply.active
        let step: Step = switch reply.kind {
        case 1: .begin(reply.delta)
        case 2: .track(reply.delta)
        case 3: .cancel
        case 4: .release(velocity: reply.delta, target: Int(reply.target))
        default: .none
        }
        return (reply.consumed, step)
    }

    package static func travel(_ offset: Double, adding delta: Double, selected: Int, count: Int, width: Double) -> (offset: Double, neighbor: Int) {
        let moved = min(max(offset + delta, selected == (count > .min ? count - 1 : .min) ? 0 : -width), selected == 0 ? 0 : width)
        let next = moved > 0 ? (selected > .min ? selected - 1 : -1) : moved < 0 && selected < .max ? selected + 1 : -1
        return (moved, next >= 0 && next < count ? next : -1)
    }

    static func offset(_ offset: Double, adding delta: Double, selected: Int, count: Int, width: Double) -> Double {
        travel(offset, adding: delta, selected: selected, count: count, width: width).offset
    }

    static func target(selected: Int, offset: Double, width: Double, velocity: Double) -> Int {
        guard let next = offset > 0 ? (selected > .min ? selected - 1 : nil) : offset < 0 && selected < .max ? selected + 1 : nil else { return selected }
        return (abs(velocity) > 180 ? (velocity > 0) == (offset > 0) : abs(offset) > width * 0.35) ? next : selected
    }
}

private extension LoomPagingFrame {
    init(_ pager: Element, width: CGFloat) {
        self.init(selected: Int64(pager.selectedPage), count: Int64(pager.pageCount), offset: pager.pagerOffset, width: width, disabled: pager.style.disabled, rtl: pager.rightToLeft)
    }
}
