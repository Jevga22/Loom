import AppKit
import LoomCore

extension LoomView {
    static let cubeFollowKey = "loom.cube"
    static let cubeFadeFollowKey = "loom.cubeFade"
    static let cubeFollowSamples = 60

    static func cubeFace(of e: Element) -> (container: Element, index: Int, state: LoomCubeState)? {
        guard let (parent, index) = Renderer.cubeFace(of: e), let state = LoomCubeState(parent.style.cube) else { return nil }
        return (parent, index, state)
    }

    func followCube(_ control: LoomNativeControl, _ e: Element, id: ObjectIdentifier) {
        let view = control.view
        guard let face = LoomView.cubeFace(of: e) else {
            cubeFollowers.remove(id)
            endCubeFollow(view)
            return
        }
        cubeFollowers.insert(id)
        if view.layer == nil { view.wantsLayer = true }
        guard let layer = view.layer else { return }
        let frame = unposedFrameInRoot(face.container)
        let box = face.state.box.map { $0.offsetBy(dx: frame.minX, dy: frame.minY) } ?? frame
        let state = face.state
        let pose = { (progress: CGFloat) in CATransform3D(self.nativeLayerTransform(LoomTransform3D(state.transform(face: face.index, at: progress, in: box)), for: control)) }
        let transform = pose(state.progress)
        let opacity = state.faceOpacity(face.index, at: state.progress)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if !CATransform3DEqualToTransform(layer.transform, transform) { layer.transform = transform }
        if layer.opacity != opacity { layer.opacity = opacity }
        CATransaction.commit()
        let settleFrom = (face.container.renderObject as? LoomLayer).flatMap { renderer.cubeSettles[ObjectIdentifier($0)] }
        if let from = settleFrom {
            layer.add(LoomView.cubeSettleTurn(from: from, to: state.progress, pose: pose), forKey: LoomView.cubeFollowKey)
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = state.faceOpacity(face.index, at: from)
            fade.toValue = opacity
            fade.duration = 0.25
            fade.timingFunction = Renderer.cubeFadeCurve
            layer.add(fade, forKey: LoomView.cubeFadeFollowKey)
        } else if !state.settle {
            layer.removeAnimation(forKey: LoomView.cubeFollowKey)
            layer.removeAnimation(forKey: LoomView.cubeFadeFollowKey)
        }
    }

    static func cubeSettleTurn(from: CGFloat, to: CGFloat, pose: (CGFloat) -> CATransform3D) -> CAKeyframeAnimation {
        let steps = cubeFollowSamples
        let turn = CAKeyframeAnimation(keyPath: "transform")
        turn.values = (0..<steps).map { step in
            let time = (Double(step) + 0.5) / Double(steps)
            return NSValue(caTransform3D: pose(from + (to - from) * CGFloat(LoomResidualCurve.bezier(time, 0.42, 0, 0.58, 1))))
        }
        turn.keyTimes = (0...steps).map { NSNumber(value: Double($0) / Double(steps)) }
        turn.calculationMode = .discrete
        turn.duration = 0.25
        return turn
    }

    func endCubeFollow(_ view: NSView) {
        guard let layer = view.layer else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.removeAnimation(forKey: LoomView.cubeFollowKey)
        layer.removeAnimation(forKey: LoomView.cubeFadeFollowKey)
        layer.transform = CATransform3DIdentity
        layer.opacity = 1
        CATransaction.commit()
    }
}
