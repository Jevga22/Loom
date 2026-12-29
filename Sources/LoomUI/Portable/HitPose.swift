import CLoomBridge
import Foundation
import LoomCore
import LoomGeometry

extension CGRect {
    func inset(by p: Insets) -> CGRect {
        CGRect(x: minX + p.leading, y: minY + p.top, width: max(0, width - p.horizontal), height: max(0, height - p.vertical))
    }
}

protocol LoomHitPoseHost {
    static func localPose(_ e: Element) -> LoomTransform3D?
    static func isPosed(_ e: Element) -> Bool
    static func escapesFrame(_ e: Element) -> Bool
    func pluginPose(_ e: Element) -> LoomTransform3D?
}

extension LoomHitPoseHost {
    static func isPosed(_ e: Element) -> Bool { e.hitFlags & hitPosed != 0 }
    static var hitPosed: UInt8 { 1 }
    static var hitEscapes: UInt8 { 2 }
    static var hitMovedChild: UInt8 { 4 }
    static var hitPosedBelow: UInt8 { 8 }

    static func inHitCircle(_ size: CGSize, _ p: CGPoint) -> Bool { Element.inHitCircle(size, p) }

    static func poseCenter(_ e: Element) -> CGPoint {
        let box = e.insetsLayer && !e.style.flipsForRightToLeft ? e.frame.inset(by: e.style.padding) : e.frame
        let anchor = e.style.transformAnchor
        return CGPoint(x: box.minX + box.width * anchor.x, y: box.minY + box.height * anchor.y)
    }

    func pluginPose(_ e: Element) -> LoomTransform3D? { nil }

    func drawnPose(_ e: Element) -> CGAffineTransform? {
        guard let t = pluginPose(e), t.m14 == 0, t.m24 == 0, t.m44 == 1 else { return Self.pose(e) }
        return Self.affine(t, about: CGPoint(x: e.frame.midX, y: e.frame.midY))
    }

    @inline(__always) static func isTranslation(_ t: LoomTransform3D) -> Bool {
        loom_matrix_translation(t.matrix)
    }

    static func unpose(_ e: Element, _ p: CGPoint) -> CGPoint? {
        guard let t = localPose(e) else { return p }
        let c = poseCenter(e)
        let hit = loom_matrix_unpose(t.matrix, p.x, p.y, c.x, c.y, false)
        return hit.found ? CGPoint(x: hit.x, y: hit.y) : nil
    }

    static func untransform(_ p: CGPoint, _ t: LoomTransform3D, _ frame: CGRect) -> CGPoint {
        let hit = loom_matrix_unpose(t.matrix, p.x, p.y, frame.midX, frame.midY, true)
        return CGPoint(x: hit.x, y: hit.y)
    }

    static func pose(_ e: Element) -> CGAffineTransform? {
        guard isPosed(e), let t = localPose(e) else { return nil }
        return affine(t, about: poseCenter(e))
    }

    static func affine(_ t: LoomTransform3D, about c: CGPoint) -> CGAffineTransform {
        if isTranslation(t) { return CGAffineTransform(translationX: t.m41, y: t.m42) }
        let m = CGAffineTransform(a: t.m11, b: t.m12, c: t.m21, d: t.m22, tx: t.m41, ty: t.m42)
        return CGAffineTransform(translationX: -c.x, y: -c.y).concatenating(m).concatenating(CGAffineTransform(translationX: c.x, y: c.y))
    }

    static func notePose(_ e: Element, _ posed: Bool) {
        if posed {
            if e.hitFlags & hitPosed == 0 {
                e.hitFlags |= hitPosed
                markParent(e)
                var x: Element? = e
                while let a = x, a.hitFlags & hitPosedBelow == 0 {
                    a.hitFlags |= hitPosedBelow
                    x = a.parent
                }
            }
            noteEscape(e)
        } else if e.hitFlags & hitPosed != 0 {
            e.hitFlags &= ~hitPosed
        }
    }

    static func noteEscape(_ e: Element) {
        guard let t = pose(e) else { return }
        var r = e.frame.applying(t)
        guard !r.isEmpty else { return }
        var x = e.parent
        while let a = x {
            x = a.parent
            if a.kind.isTransparent { continue }
            if CGRect(origin: .zero, size: a.frame.size).contains(r) || a.kind.isScroll || a.style.clip { return }
            if a.hitFlags & hitEscapes == 0 {
                a.hitFlags |= hitEscapes
                markParent(a)
            }
            r = r.offsetBy(dx: a.frame.minX, dy: a.frame.minY)
            if let t = pose(a) { r = r.applying(t) }
        }
    }

    static func markParent(_ e: Element) {
        var x = e.parent
        while let a = x {
            if !a.kind.isTransparent {
                a.hitFlags |= hitMovedChild
                return
            }
            x = a.parent
        }
    }

    @inline(__always) static func escapesFrame(_ e: Element) -> Bool {
        e.hitFlags & hitEscapes != 0 && !e.kind.isScroll && !e.style.clip
    }

    func drawnFrameInRoot(_ e: Element) -> CGRect {
        e.frameInRoot(from: drawnPose(e).map(e.frame.applying) ?? e.frame, pose: drawnPose)
    }

    func unposedFrameInRoot(_ e: Element) -> CGRect {
        var known = [ObjectIdentifier: [Value]]()
        if e.kind != .media, let view = self as? LoomView, let page = view.presentedPage, let path = view.runtime.pagePath(to: e, &known),
           let frame = page.readFrame([.string("frame"), .list(path)]) { return view.viewRect(fromProjection: frame) }
        return e.frameInRoot(from: e.kind == .media ? e.frame.inset(by: e.style.padding) : e.frame)
    }

    func drawnPoint(_ p: CGPoint, in e: Element) -> CGPoint? {
        var q = p
        if let parent = e.parent {
            guard let c = drawnContentPoint(p, in: parent) else { return nil }
            q = c
        }
        if e.kind.isTransparent { return q }
        if e.hitFlags & Self.hitPosed != 0 {
            guard let u = Self.unpose(e, q) else { return nil }
            q = u
        }
        return CGPoint(x: q.x - e.frame.minX, y: q.y - e.frame.minY)
    }

    func drawnContentPoint(_ p: CGPoint, in e: Element) -> CGPoint? {
        guard var q = drawnPoint(p, in: e) else { return nil }
        if e.kind.isScroll {
            q.x += e.scrollOffset.x
            q.y += e.scrollOffset.y
        }
        return q
    }

    func drawnContains(_ e: Element, _ p: CGPoint) -> Bool {
        guard let q = drawnPoint(p, in: e) else { return false }
        return CGRect(origin: .zero, size: e.frame.size).contains(q)
    }
}
