import CLoomBridge
import Foundation

public enum LoomSegmentsTransition: Equatable {
    case immediate
    case easeOut(TimeInterval)
    case spring(TimeInterval)
}

public struct LoomCompactSegmentStyle: Equatable {
    public let height: CGFloat
    public let fontSize: CGFloat
    public let minimumSlotWidth: CGFloat
    public let titleInset: CGFloat
    public let selectionInset: CGFloat
    public let springDuration: TimeInterval
    public let track: ColorRef
    public let selection: ColorRef
    public let inactiveText: ColorRef
    public let rightToLeft: Bool

    public init(height: CGFloat, fontSize: CGFloat, minimumSlotWidth: CGFloat, titleInset: CGFloat,
                selectionInset: CGFloat, springDuration: TimeInterval, track: ColorRef, selection: ColorRef, inactiveText: ColorRef,
                rightToLeft: Bool = false) {
        self.height = height
        self.fontSize = fontSize
        self.minimumSlotWidth = minimumSlotWidth
        self.titleInset = titleInset
        self.selectionInset = selectionInset
        self.springDuration = springDuration
        self.track = track
        self.selection = selection
        self.inactiveText = inactiveText
        self.rightToLeft = rightToLeft
    }

    public func slotWidths(_ labelSizes: [CGSize]) -> [CGFloat] {
        labelSizes.map { max(minimumSlotWidth, ceil($0.width) + titleInset * 2) }
    }
}

public struct LoomSegmentsLayout {
    public var bounds: CGRect = .zero
    public var labelSizes: [CGSize] = []
    public var compact = false
    public var compactStyle: LoomCompactSegmentStyle?
    public var overlapping = false
    public var elementRightToLeft = false
    public var fillsHeight = false

    public init() {}

    public init(bounds: CGRect, labelSizes: [CGSize] = [], style: ElementStyle, rightToLeft: Bool,
                compactStyle: LoomCompactSegmentStyle? = nil, fillsHeight: Bool = false) {
        self.bounds = bounds
        self.labelSizes = labelSizes
        compact = style.compact
        self.compactStyle = compactStyle
        overlapping = style.overlapping
        elementRightToLeft = rightToLeft
        self.fillsHeight = fillsHeight
    }

    fileprivate var look: LoomSegmentsLook {
        LoomSegmentsLook(width: bounds.width, height: bounds.height, customHeight: Double(compactStyle?.height ?? 0),
                         minimum: Double(compactStyle?.minimumSlotWidth ?? 0), inset: Double(compactStyle?.titleInset ?? 0),
                         selection: Double(compactStyle?.selectionInset ?? 0), compact: compact, custom: compactStyle != nil,
                         overlapping: overlapping, rightToLeft: rightToLeft, fillsHeight: fillsHeight)
    }

    fileprivate var labelWidths: [Double] { labelSizes.map { Double($0.width) } }

    public var controlHeight: CGFloat { loom_segments_height(look) }

    public var selectionInset: CGFloat { compactStyle?.selectionInset ?? LoomSegmentsGeometry.lensInset }
    public var slotInset: CGFloat { compactStyle == nil ? LoomSegmentsGeometry.lensInset : 0 }
    public var availableWidth: CGFloat { max(0, bounds.width - slotInset * 2) }
    public var springDuration: TimeInterval { compactStyle?.springDuration ?? 0.4 }
    public var rightToLeft: Bool { elementRightToLeft || compactStyle?.rightToLeft == true }

    public var slotWidths: [CGFloat] {
        var widths = labelWidths
        loom_segments_widths(look, &widths, widths.count)
        return widths.map { CGFloat($0) }
    }

    public var maximumScrollOffset: CGFloat { loom_segments_maximum(look, labelWidths, labelSizes.count) }

    public func slots(scrollOffset: CGFloat) -> [CGRect] {
        var slots = [LoomControlRect](repeating: LoomControlRect(), count: labelSizes.count)
        loom_segments_slots(look, labelWidths, slots.count, scrollOffset, &slots, slots.count)
        return slots.map(LoomStepSliderGeometry.rect)
    }

    public func pillFrame(at position: CGFloat, slots: [CGRect]) -> CGRect {
        let frame = LoomSegmentsGeometry.selectionFrame(at: position, slots: slots)
        return overlapping || compactStyle != nil ? frame.insetBy(dx: selectionInset, dy: selectionInset) : frame
    }

    public func labelFrame(size: CGSize, slot: CGRect, scale: CGFloat) -> CGRect {
        LoomStepSliderGeometry.rect(loom_segments_label(look, LoomVectorPoint(x: size.width, y: size.height), LoomControlRect(slot), scale))
    }

    public func textFrame(size: CGSize, label: CGSize, scale: CGFloat) -> CGRect {
        let label = LoomVectorPoint(x: label.width, y: label.height)
        return LoomStepSliderGeometry.rect(loom_segments_text(look, LoomVectorPoint(x: size.width, y: size.height), label, scale))
    }

    public func iconFrame(at index: Int, textWidth: CGFloat, label: CGSize, scale: CGFloat) -> CGRect {
        LoomStepSliderGeometry.rect(loom_segments_icon(look, index, textWidth, LoomVectorPoint(x: label.width, y: label.height), scale))
    }

    public func pressedSlot(at p: CGPoint, slots: [CGRect]) -> Int? {
        let hit = loom_segments_hit(look, p.x, slots.map { LoomControlRect($0) }, slots.count)
        return hit < 0 ? nil : hit
    }
}

public struct LoomSegmentsState {
    public enum Change: Equatable {
        case none
        case layout(LoomSegmentsTransition)
        case selection(CGFloat, animated: Bool)
    }

    public struct Pick: Equatable {
        public let index: Int
        public let changed: Bool

        public init(index: Int, changed: Bool) { (self.index, self.changed) = (index, changed) }
    }

    public struct Movement: Equatable {
        public let transition: LoomSegmentsTransition
        public let fadesLabels: Bool

        public init(transition: LoomSegmentsTransition, fadesLabels: Bool) { (self.transition, self.fadesLabels) = (transition, fadesLabels) }
    }

    public static let dragThreshold: CGFloat = 2
    public static let compactReach: CGFloat = 24

    public var layout = LoomSegmentsLayout() {
        didSet { labels = layout.labelWidths }
    }
    private var labels: [Double] = []
    private var state = LoomSegmentsRecord()
    private var options: Value = .null
    private var pressed: [LoomControlRect] = []

    public var lifted: Bool {
        get { state.lifted }
        set { state.lifted = newValue }
    }
    public var scrollOffset: CGFloat { state.offset }
    public var position: CGFloat? { state.shown ? state.position : nil }
    public var selectedIndex: Int? {
        get { state.selected ? state.index : nil }
        set {
            state.selected = newValue != nil
            state.index = newValue ?? 0
        }
    }
    public var isTracking: Bool { state.held }
    public var slots: [CGRect] { layout.slots(scrollOffset: scrollOffset) }

    public init() {}

    public mutating func follow(_ steps: Value, overlapping: Bool, index: Int?, count: Int) -> (restarts: Bool, change: Change) {
        let next = overlapping ? steps : .null
        defer { options = next }
        let step = loom_segments_follow(state, options != next, overlapping, index ?? 0, index != nil, count, layout.labelSizes.count)
        return (step.answer, adopt(step))
    }

    public mutating func apply(index: Int?, position next: Double?, count: Int, resets: Bool, clears: Bool = false) -> Change {
        adopt(loom_segments_apply(state, layout.look, labels, labels.count, index ?? 0, index != nil, next ?? 0, next != nil, count, resets, clears))
    }

    public mutating func reveal(at position: CGFloat) {
        state = loom_segments_reveal(state, layout.look, labels, labels.count, position).state
    }

    public mutating func scroll(to offset: CGFloat) -> Change {
        adopt(loom_segments_scroll(state, layout.look, labels, labels.count, offset))
    }

    public mutating func fitViewport() -> CGFloat {
        let step = loom_segments_viewport(state, layout.look, labels, labels.count)
        state = step.state
        return step.value
    }

    public mutating func select(_ position: CGFloat, animated: Bool, now: TimeInterval, reduceMotion: @autoclosure () -> Bool) -> Movement {
        let step = loom_segments_select(state, layout.look, layout.springDuration, position, animated, now, reduceMotion())
        state = step.state
        let transition: LoomSegmentsTransition
        switch step.kind {
        case 1:
            transition = .spring(step.value)
        case 2:
            transition = .easeOut(step.value)
        default:
            transition = .immediate
        }
        return Movement(transition: transition, fadesLabels: step.flag)
    }

    public mutating func press(at p: CGPoint) -> Bool {
        var slots = [LoomControlRect](repeating: LoomControlRect(), count: labels.count)
        let step = loom_segments_press(state, layout.look, labels, labels.count, LoomVectorPoint(x: p.x, y: p.y), &slots, slots.count)
        guard step.answer else { return false }
        state = step.state
        pressed = slots
        return true
    }

    public mutating func lift(permitted: Bool) -> Change {
        adopt(loom_segments_lift(state, permitted))
    }

    public mutating func drag(to p: CGPoint) -> Change {
        adopt(loom_segments_drag(state, layout.look, labels, labels.count, pressed, pressed.count, LoomVectorPoint(x: p.x, y: p.y)))
    }

    public mutating func release(at p: CGPoint) -> (pick: Pick?, change: Change) {
        let picked = loom_segments_release(state, layout.look, labels, labels.count, pressed, pressed.count, LoomVectorPoint(x: p.x, y: p.y))
        let pick = picked.picked ? Pick(index: picked.index, changed: picked.changed) : nil
        return (pick, adopt(picked.step))
    }

    public mutating func cancel() -> Change {
        adopt(loom_segments_cancel(state))
    }

    private mutating func adopt(_ step: LoomSegmentsStep) -> Change {
        state = step.state
        switch step.kind {
        case 1:
            return .layout(.immediate)
        case 2:
            return .selection(step.value, animated: step.flag)
        default:
            return .none
        }
    }
}
