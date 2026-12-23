import LoomCore
import LoomUI
import LoomSIMD

extension LoomPhysicsPlugin: LoomSpatialAudioSource {
    public var spatialIs3D: Bool { false }

    public var spatialPaused: Bool {
        if let c = container, case let .record(r) = c.style.physics, let p = r["paused"] { return p.isTruthy }
        return config.paused
    }

    public func spatialContains(_ element: Element) -> Bool {
        index[ObjectIdentifier(element)] != nil || movesWithCamera(element)
    }

    public func spatialPosition(of element: Element) -> SIMD3<Float>? {
        guard let view, let container else { return nil }
        let origin = view.absoluteFrame(container).origin
        let point: V2
        if let i = index[ObjectIdentifier(element)] {
            point = world.position(bodies[i].id) * config.scale
        } else if movesWithCamera(element) {
            let frame = view.absoluteFrame(element)
            point = V2(Float(frame.midX + element.style.offsetX - origin.x), Float(frame.midY + element.style.offsetY - origin.y))
        } else {
            return nil
        }
        let p = shownPoint(point)
        return SIMD3(Float(origin.x) + p.x, Float(origin.y) + p.y, 0)
    }

    private func movesWithCamera(_ element: Element) -> Bool {
        guard game.camera != nil, let container else { return false }
        var ancestor = element.layoutParent
        while let parent = ancestor, parent.kind != .scene3D {
            if parent === container { return true }
            ancestor = parent.layoutParent
        }
        return false
    }

    public func spatialListener() -> LoomAudioListener? { nil }
}
