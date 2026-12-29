import CLoomHost
import Foundation
import LoomCore
import LoomCoreAnimation

enum DesktopSpinner {
    static func colorRef(_ e: Element) -> ColorRef? { e.style.foreground ?? e.style.tint }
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
