#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomNavigation

public typealias LoomStageCurve = LoomNavigation.LoomStageCurve

public extension LoomParabola {
    @discardableResult
    static func animate(_ layer: SimpleLayer, fromPoint: CGPoint, toPoint: CGPoint, in window: LoomViewWindow, completion: ((Bool) -> Void)? = nil, duration: Double = 0.2) -> LoomPresentationHost {
        let overlay = LoomPresentationHost(frame: window.root.bounds), path = points(from: fromPoint, to: toPoint, elevation: 50)
        layer.removeFromSuperlayer()
        layer.frame.origin = CGPoint(x: toPoint.x - layer.frame.width / 2, y: toPoint.y - layer.frame.height / 2)
        overlay.layer?.addSublayer(layer)
        window.root.addSubview(overlay)
        let frames = LoomKeyframes(values: ["x": path.map { Double($0.x - toPoint.x) }, "y": path.map { Double($0.y - toPoint.y) }, "scale": path.indices.map { 2 - abs(Double($0) / Double(path.count - 1) * 2 - 1) }],
                                   duration: duration, repeatCount: 1, autoreverse: false, delay: 0, timing: .named("linear"))
        layer.applyKeyframes(frames, LoomKeyframeMirrorOptions(maximumDuration: duration, maximumRepeats: 1, holdsLastFrame: false, completesWhenCut: true)) { [weak overlay] in
            completion?(true)
            overlay?.removeFromSuperview()
        }
        return overlay
    }
}

public extension LoomHost {
    func shake(beep: Bool = true) {
        if beep { LoomModalMorph.beep() }
        guard let layer = hostView?.layer else { return }
        layer.applyKeyframes(LoomShakeMotion.keyframes, LoomKeyframeMirrorOptions(maximumDuration: 1, maximumRepeats: Float(LoomShakeMotion.repeats)), completion: nil)
    }
}
#endif
