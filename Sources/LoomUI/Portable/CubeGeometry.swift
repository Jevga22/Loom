import Foundation
import LoomCore
import LoomGeometry

enum LoomCubeGeometry {
    static let perspective: LoomTransform3D = {
        var t = LoomTransform3D.identity
        t.m34 = 1.0 / -3500
        return t
    }()

    static func faceTransform(index: Int, width: CGFloat, direction: CGFloat) -> LoomTransform3D {
        guard index == 1 else { return .identity }
        var t = LoomTransform3D.identity
        if direction > 0 {
            t = t.translatedBy(x: -width, y: 0, z: 0)
            t = t.rotatedBy(angle: -.pi / 2, x: 0, y: 1, z: 0)
        } else {
            t = t.rotatedBy(angle: .pi / 2, x: 0, y: 1, z: 0)
            t = t.translatedBy(x: width, y: 0, z: 0)
        }
        let d = width / 2
        return LoomTransform3D.identity
            .translatedBy(x: -d, y: 0, z: 0)
            .concatenating(t)
            .concatenating(LoomTransform3D.identity.translatedBy(x: d, y: 0, z: 0))
    }

    static func sublayerTransform(progress: CGFloat, direction: CGFloat, half: CGFloat) -> LoomTransform3D {
        let rotation = LoomTransform3D(rotationAngle: direction * (.pi / 2) * progress, x: 0, y: 1, z: 0)
        let translation = LoomTransform3D.identity.translatedBy(x: direction * half * progress, y: 0, z: -half * progress)
        return rotation.concatenating(translation).concatenating(perspective)
    }

    static func pivoted(_ t: LoomTransform3D, dx: CGFloat, dy: CGFloat) -> LoomTransform3D {
        guard dx != 0 || dy != 0 else { return t }
        return LoomTransform3D.identity
            .translatedBy(x: -dx, y: -dy, z: 0)
            .concatenating(t)
            .concatenating(LoomTransform3D.identity.translatedBy(x: dx, y: dy, z: 0))
    }

    static func transform(state: LoomCubeState, face index: Int, at progress: CGFloat, in box: CGRect) -> LoomTransform3D {
        let local = faceTransform(index: index, width: box.width, direction: state.direction)
            .concatenating(sublayerTransform(progress: progress, direction: state.direction, half: box.width / 2))
        return LoomTransform3D.identity
            .translatedBy(x: -box.midX, y: -box.midY, z: 0)
            .concatenating(local)
            .concatenating(LoomTransform3D.identity.translatedBy(x: box.midX, y: box.midY, z: 0))
    }

    static func boxOffset(_ state: LoomCubeState, center: CGPoint) -> (dx: CGFloat, dy: CGFloat) {
        guard let box = state.box else { return (0, 0) }
        return (box.midX - center.x, box.midY - center.y)
    }

    static func container(of e: Element) -> Element? {
        var node = e
        for _ in 0 ..< 3 {
            guard let p = node.parent else { return nil }
            if p.style.cube != .null { return p }
            guard p.renderObject == nil, p.kind == .forEach || (p.kind == .group && p.children.count == 1) else { return nil }
            node = p
        }
        return nil
    }

    static func faces(of container: Element) -> [Element] {
        var faces: [Element] = []
        for child in container.children {
            let rows = child.kind == .forEach && child.renderObject == nil ? child.children : [child]
            for row in rows {
                faces.append(row.kind == .group && row.children.count == 1 && row.renderObject == nil ? row.children[0] : row)
                if faces.count == 2 { return faces }
            }
        }
        return faces
    }

    static func face(of e: Element) -> (container: Element, index: Int)? {
        guard let container = container(of: e), let index = faces(of: container).firstIndex(where: { $0 === e }) else { return nil }
        return (container, index)
    }
}
