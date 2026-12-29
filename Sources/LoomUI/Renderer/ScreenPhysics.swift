import Foundation
#if !LOOM_ANDROID_DEMO
import LoomUI
#endif

enum BodyPointer: Int { case down = 4, drag, up, cancel }

extension Screen {
    #if LOOM_PORTABLE && !LOOM_ANDROID_DEMO
    public var effectBudget: LoomEffectBudget? { hostingView?.effectBudget }
    #endif

    #if LOOM_PORTABLE && !os(Android)
    func setPhysicsBudget() -> Bool {
        runtime.setPhysicsBudget(effectBudget, focused: painter.isActive() && painter.glass.keyWindow(), visible: loomIsVisible)
    }
    #endif

    @discardableResult func bodyPointer(_ phase: BodyPointer, _ p: CGPoint) -> Bool {
        #if LOOM_PORTABLE && !os(Android)
        guard drawsRustPage, painter.bodies != nil else { return false }
        return hostedPage?.physicsPointer(phase.rawValue, p) == true
        #else
        return false
        #endif
    }
}
