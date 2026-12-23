import Foundation

struct RoundedClip {
    let rect: CGRect
    let radii: Radii

    func reaches(_ view: CGRect) -> Bool {
        let r = CGFloat(max(radii.tl, radii.tr, radii.br, radii.bl))
        return (view.minX < rect.minX + r || view.maxX > rect.maxX - r) && (view.minY < rect.minY + r || view.maxY > rect.maxY - r)
    }

    func quad(_ view: CGRect, _ own: Radii) -> (rect: CGRect, radii: Radii, isExact: Bool) {
        let shared = view.intersection(rect)
        guard !shared.isNull, shared.width > 0, shared.height > 0 else { return (.zero, own, true) }
        guard reaches(shared) else { return (view, own, true) }
        var meets = false, crosses = false, cutsOwn = false
        func radius(_ right: Bool, _ low: Bool, _ own: Double, _ outer: Double) -> Double {
            func corner(_ r: CGRect) -> CGPoint { CGPoint(x: right ? r.maxX : r.minX, y: low ? r.maxY : r.minY) }
            func isKept(_ r: CGRect) -> Bool { abs(corner(r).x - corner(shared).x) < 0.5 && abs(corner(r).y - corner(shared).y) < 0.5 }
            func bends(_ r: CGRect, _ radius: Double) -> Bool {
                let at = corner(r), side = CGFloat(radius)
                let arc = CGRect(x: right ? at.x - side : at.x, y: low ? at.y - side : at.y, width: side, height: side).intersection(shared)
                return arc.width > 0 && arc.height > 0
            }
            let ends = isKept(view), rounds = outer > 0 && isKept(rect)
            if rounds { meets = true } else if bends(rect, outer) { crosses = true }
            if !ends, bends(view, own) { cutsOwn = true }
            return max(ends ? own : 0, rounds ? outer : 0)
        }
        var out = Radii()
        out.tl = radius(false, false, own.tl, radii.tl)
        out.tr = radius(true, false, own.tr, radii.tr)
        out.br = radius(true, true, own.br, radii.br)
        out.bl = radius(false, true, own.bl, radii.bl)
        guard meets else { return (view, own, !crosses) }
        return (shared, out, !crosses && !cutsOwn && out == out.clamped(shared.size))
    }

    func pieces(_ view: CGRect, _ own: Radii) -> [(area: CGRect, isOwn: Bool)] {
        let top = rect.minY + CGFloat(max(radii.tl, radii.tr)), bottom = rect.maxY - CGFloat(max(radii.bl, radii.br))
        var out: [(area: CGRect, isOwn: Bool)] = []
        func add(_ x0: CGFloat, _ y0: CGFloat, _ x1: CGFloat, _ y1: CGFloat, _ isOwn: Bool) {
            guard x1 > x0, y1 > y0 else { return }
            let area = CGRect(x: x0, y: y0, width: x1 - x0, height: y1 - y0).intersection(view)
            if area.width > 0, area.height > 0 { out.append((area, isOwn)) }
        }
        func corner(_ right: Bool, _ width: Double, _ y0: CGFloat, _ y1: CGFloat) {
            func edge(_ r: CGRect, _ radii: Radii, _ y: CGFloat) -> CGFloat {
                let inset = CGFloat(right ? Self.inset(y, r, radii.tr, radii.br) : Self.inset(y, r, radii.tl, radii.bl))
                return right ? -r.maxX + inset : r.minX + inset
            }
            let x0 = right ? rect.maxX - CGFloat(width) : rect.minX, x1 = right ? rect.maxX : rect.minX + CGFloat(width)
            var from = max(y0, view.minY), isOwn = false
            for y in stride(from: from, to: min(y1, view.maxY), by: 0.5) {
                let next = edge(view, own, y + 0.25) >= edge(rect, radii, y + 0.25)
                guard next != isOwn else { continue }
                add(x0, from, x1, y, isOwn)
                (from, isOwn) = (y, next)
            }
            add(x0, from, x1, y1, isOwn)
        }
        corner(false, radii.tl, rect.minY, top)
        add(rect.minX + CGFloat(radii.tl), rect.minY, rect.maxX - CGFloat(radii.tr), top, true)
        corner(true, radii.tr, rect.minY, top)
        add(rect.minX, top, rect.maxX, bottom, true)
        corner(false, radii.bl, bottom, rect.maxY)
        add(rect.minX + CGFloat(radii.bl), bottom, rect.maxX - CGFloat(radii.br), rect.maxY, true)
        corner(true, radii.br, bottom, rect.maxY)
        return out
    }

    private static func inset(_ y: CGFloat, _ r: CGRect, _ top: Double, _ bottom: Double) -> Double {
        func arc(_ radius: Double, _ distance: CGFloat) -> Double {
            let left = radius - max(0, Double(distance))
            return left <= 0 ? 0 : radius - (radius * radius - left * left).squareRoot()
        }
        return max(arc(top, y - r.minY), arc(bottom, r.maxY - y))
    }
}
