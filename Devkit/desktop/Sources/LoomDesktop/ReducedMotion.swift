import LoomCore
#if os(macOS)
import AppKit

enum ReducedMotion {
    static func install() {
        LoomStandardLibrary.reduceMotionSource = (current: { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }, observe: observe)
    }

    static func followTransparency() {
        SystemDisplay.follow(reduceTransparency: { NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency }, observe: observe)
    }

    private static func observe(_ changed: @escaping () -> Void) -> () -> Void {
        let center = NSWorkspace.shared.notificationCenter
        let token = center.addObserver(forName: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil, queue: .main) { _ in changed() }
        return { center.removeObserver(token) }
    }
}
#endif
