import CLoomHost
import Foundation

extension LoomDustHole {
    init(rect: CGRect, radii: Radii) {
        self.init(x: rect.minX, y: rect.minY, width: rect.width, height: rect.height, tl: radii.tl, tr: radii.tr, br: radii.br, bl: radii.bl)
    }

    func contains(_ point: CGPoint) -> Bool { loom_panel_masked(self, point.x, point.y) }
}

final class MediaDust {
    typealias Hole = LoomDustHole
    private var fade = LoomDustFade()
    private var dots = [LoomDustDot](repeating: .init(), count: 256)
    var fading: Bool { fade.fading }

    func update(revealed: Bool, at time: Double) -> Double {
        fade = loom_panel_fade(fade, revealed, time)
        return fade.opacity
    }

    func draw(_ bounds: CGRect, stationary: Bool, time: Double, limit: Int?, holes: [Hole], paint: (_ x: Double, _ y: Double, _ side: Double, _ alpha: Double) -> Void) {
        while true {
            let count = loom_panel_dots(bounds.minX, bounds.minY, bounds.width, bounds.height, stationary, time, limit ?? -1, holes, holes.count, &dots, dots.count)
            if count <= dots.count {
                for dot in dots.prefix(count) { paint(dot.x, dot.y, dot.side, dot.alpha) }
                return
            }
            dots = Array(repeating: .init(), count: count + count / 2)
        }
    }
}
