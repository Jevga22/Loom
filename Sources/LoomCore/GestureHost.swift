import Foundation

package struct LoomGestureTarget {
    weak var element: Element?
    private let anchor: LoomLazyAnchor?

    init(_ element: Element, in runtime: LoomRuntime) {
        self.element = element
        anchor = LoomLazyAnchor.capture(for: element, in: runtime)
    }

    mutating func current(in runtime: LoomRuntime) -> Element? {
        if let anchor { element = anchor.resolve(current: element, in: runtime) }
        return element
    }
}

package struct LoomGestureState {
    package var drag: LoomDragGesture?
    package var press: LoomGestureTarget?
    package var pressedPoint: CGPoint = .zero
    package weak var magnifyTarget: Element?
    package var magnifyResolved = false
    package weak var rotateTarget: Element?
    package var rotateResolved = false
    package var pinchMonitor: LoomEventMonitor?
    package weak var scrollTarget: Element?
    package var scrollResolved = false
    package var scrollMomentumClaimed = false
    weak var scrollMomentumTarget: Element?
    var scrollPoint: CGPoint = .zero
    var pinchPoint: CGPoint = .zero

    package init() {}

    package var isActive: Bool { drag?.active == true || magnifyTarget != nil || rotateTarget != nil }
}

package protocol LoomGestureHost: AnyObject {
    var runtime: LoomRuntime { get }
    var gestures: LoomGestureState { get set }
    var dragThreshold: CGFloat { get }
    var heldModifiers: LoomModifierFlags { get }
    var isInWindow: Bool { get }
    var tracksPointer: Bool { get set }

    func hit(_ e: Element, _ p: CGPoint, _ match: (Element) -> Bool) -> (Element, CGPoint)?
    func isInteractive(_ e: Element) -> Bool
    func rect(of e: Element) -> CGRect
    func deferOffscreenRows()
    func dragDidEnd()
    func updateIfPending()
    func updateNow()
    func monitorPinches(_ handle: @escaping (LoomPinchEvent) -> Bool) -> LoomEventMonitor
}
