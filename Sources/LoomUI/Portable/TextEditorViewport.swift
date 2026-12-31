import CLoomBridge
import Foundation
import LoomCore
import LoomGeometry

extension LoomTextEditor {
    var textOriginY: CGFloat {
        textInset.height - (scrollsWithinBounds ? scrollOffset : 0)
    }

    public var maximumScrollOffset: CGFloat {
        guard scrollsWithinBounds, let viewport else { return 0 }
        return max(0, contentSize.height - viewport.height)
    }

    public func scroll(to offset: CGFloat) {
        stopBounce()
        setScrollOffset(min(max(0, offset), maximumScrollOffset))
    }

    func setScrollOffset(_ value: CGFloat) {
        guard value != scrollOffset else { return }
        scrollOffset = value
        reportAttachmentFrames()
        refresh()
        onScrollOffsetChange?(value)
    }

    func clampScrollOffset() {
        guard bounceTimer == nil else { return }
        setScrollOffset(min(max(0, scrollOffset), maximumScrollOffset))
    }

    public func revealCaret() {
        guard viewport != nil else { return }
        let rect = caretRect(at: head)
        if let revealHandler, revealHandler(rect) { return }
        if scrollsWithinBounds { return revealWithinBounds(rect) }
        revealInEnclosingView(rect)
    }

    func revealWithinBounds(_ rect: CGRect) {
        guard let viewport else { return }
        if rect.minY < 0 {
            scroll(to: scrollOffset + rect.minY)
        } else if rect.maxY > viewport.height {
            scroll(to: scrollOffset + min(rect.maxY - viewport.height, rect.minY))
        }
    }

    func autoscrollWithinBounds(toward point: CGPoint) {
        guard scrollsWithinBounds, let viewport else { return }
        let past = CGFloat(loom_wheel_autoscroll(true, maximumScrollOffset, point.y, 0, viewport.height))
        if past != 0 { scroll(to: scrollOffset + min(24, max(-24, past))) }
    }

    func handleScrollWheel(_ event: LoomInputEvent) -> Bool {
        guard scrollsWithinBounds else { return false }
        let phase = UInt64(event.eventPhase.rawValue), momentum = UInt64(event.eventMomentum.rawValue)
        let maximum = maximumScrollOffset
        let unit = phase == 0 && momentum == 0 && !event.hasPreciseScrollingDeltas ? lines.typedHeight : 1
        let step = loom_editor_wheel(lines.session, scrollOffset, maximum, event.scrollingDeltaY * unit, phase, momentum, bounceTimer != nil)
        guard step.handled else { return false }
        if step.stop { stopBounce() }
        setScrollOffset(step.offset)
        if step.recovery.isFinite { bounceBack(to: step.recovery) }
        return true
    }

    private func bounceBack(to target: CGFloat) {
        stopBounce()
        let from = scrollOffset
        let start = ProcessInfo.processInfo.systemUptime
        let duration = scrollBounceDuration
        guard duration > 0 else { return setScrollOffset(target) }
        bounceTimer = startTimer(interval: 1.0 / 60) { editor in
            let progress = min(1, (ProcessInfo.processInfo.systemUptime - start) / duration)
            let eased = 1 - pow(1 - progress, 3)
            editor.setScrollOffset(from + (target - from) * CGFloat(eased))
            if progress >= 1 { editor.stopBounce() }
        }
    }

    func stopBounce() {
        bounceTimer?.invalidate()
        bounceTimer = nil
    }
}
