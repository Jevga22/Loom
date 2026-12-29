import CLoomHost
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomGeometry

enum DesktopSpinner {
    static func phase(at time: Double) -> Int { loom_panel_phase(time) }
    static func wake(at time: Double) -> Double { loom_panel_wake(time) }
    static func colorRef(_ e: Element) -> ColorRef? { e.style.foreground ?? e.style.tint }

    static func segments(in rect: CGRect, at time: Double) -> [(start: CGPoint, end: CGPoint, width: Double, alpha: Double)] {
        var fins = [LoomPanelFin](repeating: .init(), count: SpinnerDrawing.finCount)
        let count = loom_panel_fins(rect.minX, rect.minY, rect.width, rect.height, time, &fins, fins.count)
        return fins.prefix(count).map { (CGPoint(x: $0.x, y: $0.y), CGPoint(x: $0.u, y: $0.v), $0.width, $0.alpha) }
    }
}

extension Painter {
    func spinnerFins(_ e: Element, _ pause: inout LoomPausedLoop, _ c: Canvas, _ rect: CGRect, _ ink: Ink) {
        pause.follow(animations.pausesLoops(e), at: time)
        let t = c.t
        let wait = loom_panel_spin(rect.minX, rect.minY, rect.width, rect.height, pause.time(at: time), pause.isPaused,
                                   t.a, t.b, t.c, t.d, t.tx, t.ty, ink.packed, ink.a * c.alpha)
        if wait > 0 { again(wait) }
    }
}
