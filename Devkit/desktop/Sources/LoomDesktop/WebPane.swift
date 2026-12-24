#if os(Linux) || os(Windows)
import Foundation
import LoomCore
import LoomNavigation
import LoomUI

protocol PlacedPane: LoomHostView {
    func place(_ frame: CGRect, clip: CGRect, in window: UInt32)
    func unplace()
    func takeFocus(step: Int32)
}

protocol PaintedPane: PlacedPane, LoomFocusObserver {
    var picture: UInt32? { get }
    var cursor: UInt32 { get }
    func mouse(_ kind: UInt32, at point: CGPoint, button: UInt32, clicks: UInt32, modifiers: UInt32)
    func scroll(at point: CGPoint, dx: Double, dy: Double, modifiers: UInt32)
}
#endif

#if (os(Linux) || os(Windows)) && LOOM_PLATFORM_SERVICES
import CLoomHost
import LoomCore
import PlatformServices
#if os(Linux)
import LinuxPortal
#else
import WindowsClipboard
#endif

final class WebPane: LoomHostView, HostWebPane, PlacedPane, LoomFocusObserver {
    weak var page: HostWebPage?

    func place(_ frame: CGRect, clip: CGRect, in window: UInt32) { page?.show(in: window, area: frame, clip: clip) }
    func unplace() { page?.hide() }
    func takeFocus(step: Int32) {
        window?.makeFirstResponder(self)
        page?.focus(step: step)
    }

    func focusChanged(_ focused: Bool) { if focused { page?.focus() } else { page?.unfocus() } }
    func pageTookFocus() { window?.makeFirstResponder(self) }
    func pageGaveFocus(back: Bool) {
        guard window?.focusTarget === self else { return }
        window?.makeFirstResponder(nil)
        Desktop.screen?.key("tab", modifiers: back ? 1 : 0)
    }

    override func frameSizeDidChange(from previous: CGSize) {
        super.frameSizeDidChange(from: previous)
        page?.sizeChanged()
    }

    private func view(_ host: PlatformHost?) -> LoomHostView? { host as? LoomHostView }

    var exposedBounds: CGRect {
        sequence(first: self as LoomHostView) { $0.superview }.reduce(bounds) { shown, view in
            view.masksToBounds ? shown.intersection(convert(view.bounds, from: view)) : shown
        }
    }
    var isConcealed: Bool { isHiddenOrHasHiddenAncestor }
    var hostWindow: PlatformWindow? { window as? PlatformWindow }
    var parentHost: PlatformHost? { superview as? PlatformHost }
    var subhosts: [PlatformHost] { subviews.compactMap { $0 as? PlatformHost } }
    var compositingSurface: PlatformSurface? { nil }
    func isWithin(_ ancestor: PlatformHost) -> Bool { view(ancestor).map { isDescendant(of: $0) } ?? false }
    func point(_ point: CGPoint, toHost target: PlatformHost?) -> CGPoint { convert(point, to: view(target)) }
    func point(_ point: CGPoint, fromHost source: PlatformHost?) -> CGPoint { convert(point, from: view(source)) }
    func rect(_ rect: CGRect, toHost target: PlatformHost?) -> CGRect { convert(rect, to: view(target)) }
    func rect(_ rect: CGRect, fromHost source: PlatformHost?) -> CGRect { convert(rect, from: view(source)) }
    func attachSlot(_ slot: PlatformHost, below sibling: PlatformHost?) {
        if let slot = view(slot) { addSubview(slot, positioned: sibling == nil ? .above : .below, relativeTo: view(sibling)) }
    }
    func deliver(_ event: PlatformInputEvent) {}

    func observeLayout(_ changed: @escaping () -> Void) -> PlatformObservation {
        let token = NotificationCenter.default.addObserver(forName: LoomHostView.frameDidChangeNotification, object: self, queue: nil) { _ in changed() }
        return PlatformBlockObservation { NotificationCenter.default.removeObserver(token) }
    }
}

#if os(Linux)
extension WebPane: PaintedPane {
    var picture: UInt32? { page?.picture }
    var cursor: UInt32 { page?.cursor ?? 0 }
    func mouse(_ kind: UInt32, at point: CGPoint, button: UInt32, clicks: UInt32, modifiers: UInt32) { page?.mouse(kind, at: point, button: button, clicks: clicks, modifiers: modifiers) }
    func scroll(at point: CGPoint, dx: Double, dy: Double, modifiers: UInt32) { page?.scroll(at: point, dx: dx, dy: dy, modifiers: modifiers) }
}
#endif
#endif
