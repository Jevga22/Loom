import Foundation
import CLoomBridge
import LoomSIMD

typealias AsciiGrid3D = LoomAsciiGrid

extension LoomAsciiGrid {
    static let maxFineCells = 4096
    static let maxFineRects = 8
    var cellPixels: SIMD2<Int> { SIMD2(cell_width, cell_height) }
    var grid: SIMD2<Int> { SIMD2(cols, rows) }
    var sceneSize: SIMD2<Int> { SIMD2(width, height) }

    private static let lock = NSLock()
    private static var layouts: [SIMD8<Int>: Self] = [:]

    static func layout(_ drawable: SIMD2<Int>, _ scale: Float, _ cell: SIMD2<Float>, _ budget: Int, shadow: Int, frames: Int) -> Self {
        let key = SIMD8(drawable.x, drawable.y, Int(scale.bitPattern), Int(cell.x.bitPattern), Int(cell.y.bitPattern), budget, shadow, frames)
        return lock.withLock {
            if let stored = layouts[key] { return stored }
            let result = loom_ascii_3d_grid(drawable.x, drawable.y, scale, cell.x, cell.y, max(0, budget), shadow, frames)
            if layouts.count == 32 { layouts.removeAll(keepingCapacity: true) }
            layouts[key] = result
            return result
        }
    }

    static func desktop(drawable: SIMD2<Int>, scale: Float, config: Ascii3DConfig, budget: Int) -> Self? {
        let result = layout(drawable, scale, config.cell, budget, shadow: 0, frames: 0)
        return result.cols == 0 ? nil : result
    }

    static func projection(gridPixels p: LoomAsciiViewport, view: SIMD2<Int>) -> M4 {
        assert(view == SIMD2(p.width, p.height))
        var m = M4(diagonal: F4(p.scale_x, p.scale_y, 1, 1))
        m.columns.3 = F4(p.left, p.top, 0, 1)
        return m
    }

    static func fineCellRects(cellPixels: SIMD2<Int>, grid: SIMD2<Int>, _ rects: [SIMD4<Float>], target: SIMD2<Int>) -> [SIMD4<Float>] {
        fineRegion(cellPixels, grid, rects, target, 2).0
    }

    static func fineRegion(_ cell: SIMD2<Int>, _ grid: SIMD2<Int>, _ rects: [SIMD4<Float>], _ target: SIMD2<Int>, _ level: Int) -> ([SIMD4<Float>], LoomAsciiRegion) {
        guard !rects.isEmpty else { return ([], LoomAsciiRegion()) }
        var result = [SIMD4<Float>](repeating: .zero, count: maxFineRects)
        let region = loom_ascii_3d_region(level, cell.x, cell.y, grid.x, grid.y, target.x, target.y,
                                          rects, min(rects.count, 32) * 4, &result, maxFineRects * 4)
        result.removeLast(maxFineRects - region.count)
        return (result, region)
    }
}

extension Scene3DModel {
    func asciiDetailRects(_ viewProj: M4) -> ([SIMD4<Float>], Int) {
        var rects: [SIMD4<Float>] = []
        var level = 2
        for n in nodes where n.hasBounds && n.shown && (n.asciiStyle == AsciiNodeStyle.heroDetail.rawValue || n.asciiStyle == AsciiNodeStyle.standardDetail.rawValue) {
            let m = viewProj.columns
            let input = [m.0, m.1, m.2, m.3, F4(n.lo, 1), F4(n.hi, 1)]
            var rect = F4.zero
            guard loom_ascii_3d_bounds(input, 24, &rect, 4) == LOOM_BRIDGE_DONE else { continue }
            rects.append(rect)
            level = max(level, Int(n.asciiDetail))
            if rects.count >= 32 { break }
        }
        return (rects, level)
    }
}
