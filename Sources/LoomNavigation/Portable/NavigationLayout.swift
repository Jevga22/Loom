import Foundation
import LoomCore
import LoomCoreAnimation

package enum NavigationLayout {
    private static let planner = LoomTokenPlan(LoomPlans.navigation)

    static func install(_ tokens: [String: Int]) { planner.install(tokens) }
    static var metrics: LoomRecord { planner.metrics }
    package static var shadowOpacity: CGFloat { metrics.dimension("shadow") }
    package static var shadowRadius: CGFloat { metrics.dimension("radius") }

    static var depth: CGFloat { metrics.dimension("depth") }

    static func pageX(_ x: CGFloat, width: CGFloat, in containerWidth: CGFloat, rightToLeft: Bool) -> CGFloat {
        rightToLeft ? containerWidth - x - width : x
    }

    static func spring(duration: TimeInterval) -> (mass: CGFloat, stiffness: CGFloat, damping: CGFloat, duration: TimeInterval, speed: Float, curve: String) {
        let style = metrics
        let base = Double(style.dimension("duration"))
        return (3, style.dimension("stiffness"), style.dimension("damping"), base, Float(base / duration), style.layoutName("springCurve"))
    }

    static func timing(duration: TimeInterval) -> LoomAnimationTiming {
        let spring = spring(duration: duration)
        return LoomAnimationTiming(kind: .spring(mass: spring.mass, stiffness: spring.stiffness, damping: spring.damping, springDuration: spring.duration), duration: duration, delay: 0)
    }
}
