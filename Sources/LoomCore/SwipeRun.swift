import CLoomBridge
import Foundation
import LoomGeometry

public struct LoomSwipeRun {
    public enum Resume: Equatable {
        case refused
        case ended
        case continues
    }

    public struct Rest {
        public let motion: LoomSwipeMotion
        public let time: Double

        public init(motion: LoomSwipeMotion, time: Double) {
            (self.motion, self.time) = (motion, time)
        }
    }

    public static let frameRate = loom_swipe_clock().frame_rate
    public static let fillHold = loom_swipe_clock().fill_hold
    public static let updateTimeout = loom_swipe_clock().update_timeout

    public let direction: CGFloat
    public private(set) var motion: LoomSwipeMotion
    public private(set) var time: Double
    public private(set) var awaitsUpdate: Bool
    public var samples: LoomSwipeSamples
    public var rest: Rest?

    public init(direction: CGFloat, time: Double) {
        self.init(direction: direction, time: time, motion: LoomSwipeMotion(), awaitsUpdate: false, samples: LoomSwipeSamples())
    }

    init(direction: CGFloat, time: Double, motion: LoomSwipeMotion, awaitsUpdate: Bool, samples: LoomSwipeSamples) {
        self.direction = direction > 0 ? 1 : -1
        self.time = time
        (self.motion, self.awaitsUpdate, self.samples) = (motion, awaitsUpdate, samples)
    }

    public var isFilling: Bool { motion.state == .filling }

    public var idleDelay: Double { samples.history.idle }

    private enum Action: UInt8 { case configure, advance, resume, begin, drag, lift, close, fill }

    @discardableResult private mutating func step(_ action: Action, at now: Double, value: CGFloat = 0, velocity: CGFloat? = nil, sampled: Double = 0, flag: Bool = false, animated: Bool = false, config: LoomSwipeConfig = .init()) -> UInt8 {
        let input = LoomSwipeStep(motion: motion.writing(), samples: samples.writing(), rest: rest?.motion.object?.id ?? 0,
            rest_time: rest?.time ?? 0, time: time, now: now, direction: direction, value: value, velocity: velocity ?? 0, sampled: sampled,
            supplied: velocity != nil, flag: flag, animated: animated, waiting: awaitsUpdate, action: action.rawValue)
        let output = loom_swipe_step(input, config)
        if output.clear_rest { rest = nil }
        time = output.time
        awaitsUpdate = output.waiting
        return output.result
    }

    public mutating func configure(_ parameters: LoomSwipeParameters, animated: Bool) {
        step(.configure, at: time, animated: animated, config: parameters.config)
    }

    public mutating func catchUp(to now: Double) { step(.advance, at: now) }

    public mutating func resume(toward direction: CGFloat, at now: Double) -> Resume {
        [Resume.refused, .ended, .continues][Int(step(.resume, at: now, value: direction))]
    }

    public mutating func begin() { step(.begin, at: time) }

    public mutating func drag(to translation: CGFloat, velocity: CGFloat? = nil, sampledAt sampled: Double, now: Double, reduceMotion: Bool) -> Bool {
        step(.drag, at: now, value: translation, velocity: velocity, sampled: sampled, flag: reduceMotion) != 0
    }

    public mutating func lift(at translation: CGFloat, velocity: CGFloat? = nil, sampledAt sampled: Double, now: Double, cancelled: Bool, animated: Bool) -> Bool {
        step(.lift, at: now, value: translation, velocity: velocity, sampled: sampled, flag: cancelled, animated: animated) != 0
    }

    public mutating func close(at now: Double, animated: Bool) { step(.close, at: now, animated: animated) }

    public mutating func fill(_ width: CGFloat, at now: Double, animated: Bool) { step(.fill, at: now, value: width, animated: animated) }

    fileprivate func deliver(_ delivered: Bool, _ busy: Bool, _ enabled: Bool, _ fill: Bool, _ close: Bool) -> LoomSwipeDelivered {
        loom_swipe_deliver(motion.object?.id ?? 0, delivered, awaitsUpdate, busy, enabled, fill, close)
    }
    public mutating func awaitUpdate() { awaitsUpdate = true }
}

public protocol LoomSwipeOptionItem {
    var group: String { get }
    var destructive: Bool { get }
    var fill: Bool { get }
    var closeOnUpdate: Bool { get }
}

public extension Element {
    var swipeFields: LoomRecord? {
        guard !style.disabled, style.onReveal != nil, case let .record(fields) = style.reveal else { return nil }
        return fields
    }
}

open class LoomRowSwipe<Option: LoomSwipeOptionItem & Equatable> {
    public enum Delivery: UInt8 {
        case fill = 1, update, close
    }
    public enum Update: Equatable {
        case keep, ended, close
        case replace(close: Bool)
    }
    public weak var element: Element?
    public let id: String
    public let rowSize: CGSize
    public var layout: LoomSwipeLayout
    public var lists: LoomSwipeOptionLists
    public private(set) var options: [Option]
    public var run: LoomSwipeRun
    public var pressed: Int?
    public private(set) var delivered = false
    public private(set) var delivering = false
    public var tracking = false
    public var refills = false
    public var completion: (() -> Void)?

    public init(element: Element, rowSize: CGSize, options: [Option], layout: LoomSwipeLayout, lists: LoomSwipeOptionLists, direction: CGFloat, time: Double) {
        self.element = element
        id = element.style.id
        self.rowSize = rowSize
        self.options = options
        self.layout = layout
        self.lists = lists
        run = LoomSwipeRun(direction: direction, time: time)
    }

    public var direction: CGFloat { run.direction }
    public var motion: LoomSwipeMotion { run.motion }
    public var time: Double { run.time }
    public var rest: LoomSwipeRun.Rest? { run.rest }
    public var primary: Option? { direction > 0 ? options.first : options.last }
    public func configure(animated: Bool) { run.configure(layout.parameters(isDestructive: primary?.destructive ?? false), animated: animated) }
    public func catchUp(to now: Double) { run.catchUp(to: now) }
    public func begin() {
        run.begin()
        pressed = nil
        delivered = false
        tracking = true
    }
    public func resume(toward direction: CGFloat, at now: Double) -> LoomSwipeRun.Resume {
        delivering ? .refused : run.resume(toward: direction, at: now)
    }
    public func close(at now: Double, animated: Bool) {
        tracking = false
        completion = nil
        pressed = nil
        run.close(at: now, animated: animated)
    }
    public func deliver(_ option: Option, busy: Bool = false) -> Delivery? {
        let result = run.deliver(delivered, busy, element?.style.onReveal != nil, option.fill, option.closeOnUpdate)
        guard let delivery = Delivery(rawValue: result.action) else { return nil }
        delivered = true
        delivering = true
        if result.stop_tracking { (tracking, refills) = (false, false) }
        if result.waiting { run.awaitUpdate() }
        return delivery
    }
    package func take(_ swipe: LoomRustSwipe) {
        (run, pressed, delivered, tracking) = (swipe.run, swipe.pressed, swipe.delivered, swipe.tracking)
        refills = run.isFilling && swipe.deadline != nil
    }
    public func finishDelivery() { delivering = false }
    public func closeAfterUpdate(active: Bool) -> Bool { active && run.awaitsUpdate }
    public func update(lists: LoomSwipeOptionLists, at now: @autoclosure () -> Double, rightToLeft: Bool, active: Bool, convert: (LoomSwipeOptionFields) -> Option) -> Update {
        guard self.lists != lists else { return .keep }
        let updated = lists.options(direction: direction, rightToLeft: rightToLeft).map(convert)
        let compatible = options.elementsEqual(updated) { $0.group == $1.group && $0.destructive == $1.destructive }
        let update = loom_swipe_refresh(compatible, compatible && options == updated, active, run.awaitsUpdate)
        guard !update.ended else { return .ended }
        self.lists = lists
        guard update.replace else { return update.close ? .close : .keep }
        run.catchUp(to: now())
        options = updated
        pressed = nil
        return .replace(close: update.close)
    }
}

public extension LoomSwipeLayout {
    func button(at point: CGPoint, shown: (Int) -> (frame: CGRect, opacity: CGFloat, scale: CGFloat)) -> Int? {
        drawingOrder.last {
            let button = shown($0)
            return loom_swipe_accepts(point.x, point.y, button.frame.minX, button.frame.minY, button.frame.width, button.frame.height, button.opacity, button.scale)
        }
    }

    func button(at point: CGPoint, in motion: LoomSwipeMotion) -> Int? {
        let index = loom_swipe_hit_button(placed?.id ?? 0, motion.object?.id ?? 0, point.x, point.y)
        return index >= 0 ? index : nil
    }
}
