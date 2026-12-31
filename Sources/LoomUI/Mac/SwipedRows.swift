import AppKit
import LoomCore

public struct LoomRevealIcon {
    let layer: CALayer
    let size: CGSize
    let verticalOffset: CGFloat
    let setPlaying: (Bool) -> Void

    static func buttons(_ reply: inout LoomRustReader, _ factory: LoomRevealIconFactory?, _ scale: CGFloat,
                        _ holders: inout [String: (holder: CALayer, icon: LoomRevealIcon)], _ serial: inout Int) -> [Value]? {
        guard let make = factory, !reply.isAtEnd, let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        for (_, entry) in holders { entry.icon.setPlaying(false) }
        holders.removeAll(keepingCapacity: true)
        var icons: [Value] = []
        while !reply.isAtEnd {
            guard let id = reply.text(), let red = reply.double(), let green = reply.double(), let blue = reply.double(), let alpha = reply.double(), let side = reply.double(),
                  let color = CGColor(colorSpace: space, components: [CGFloat(red), CGFloat(green), CGFloat(blue), CGFloat(alpha)]) else { return nil }
            guard let icon = make(id, color, CGFloat(side), scale) else { icons.append(.null); continue }
            serial += 1
            let name = "swipe:\(serial):\(id)", holder = CALayer()
            icon.layer.frame = CGRect(origin: .zero, size: icon.size)
            holder.addSublayer(icon.layer)
            holders[name] = (holder, icon)
            icon.setPlaying(true)
            icons.append(.list([.string(name), .double(Double(icon.size.width)), .double(Double(icon.size.height)), .double(Double(icon.verticalOffset)), .bool(false)]))
        }
        return icons
    }

    public init(layer: CALayer, size: CGSize, verticalOffset: CGFloat, setPlaying: @escaping (Bool) -> Void) {
        self.layer = layer
        self.size = size
        self.verticalOffset = verticalOffset
        self.setPlaying = setPlaying
    }
}

public typealias LoomRevealIconFactory = (_ action: String, _ color: CGColor, _ maxSide: CGFloat, _ displayScale: CGFloat) -> LoomRevealIcon?

struct LoomSwipeHeldEvent {
    let event: LoomInputEvent
    let point: CGPoint
}

/// The swiped row is the Rust page's: the view hands it the wheel and reads back what it holds open.
extension LoomView {
    public var isRevealActive: Bool { pageRow?.isActive == true }

    public var isRevealOpen: Bool { pageRow?.isOpen == true }

    public var isTrackingReveal: Bool { pageRow?.isTracked == true }

    var openRowHasEdge: Bool { pageRow?.hasEdge == true }

    public func closeReveal(animated: Bool = true) {
        rustPage?.closeRows(animated: animated)
    }

    func finishAllReveals() {
        heldRowWheel = nil
        rustPage?.closeRows(animated: false, drops: true)
    }

    public func handleRevealScrollWheel(_ event: LoomInputEvent, at point: CGPoint?) -> Bool {
        rustPage?.wheelRows(event, at: point) ?? false
    }

    var isRevealScrollInverted: Bool { revealScrollInverted?() ?? LoomView.isScrollInverted }

    func revealScrollStarted() { pendingReveal = nil; layerScroll?.yieldTouch() }

    func replayRevealScroll(_ held: LoomSwipeHeldEvent) { if let event = held.event.appKitEvent { scrollWheelAfterReveal(event, at: held.point) } }

    func claimRevealScroll(_ event: LoomInputEvent) { if let event = event.appKitEvent { onClaimedRevealScroll?(event) } }
}
