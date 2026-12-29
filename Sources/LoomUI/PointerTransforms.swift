import Foundation
import LoomCore
import LoomGeometry

typealias LoomPointerBinding = LoomPointerTransformBinding<LoomLayer>
typealias LoomPointerTransforms = LoomPointerTransformDriver<LoomViewPointerHost>

final class LoomViewPointerHost: LoomPointerTransformHost {
    private weak var view: LoomView?
    private weak var layerHost: LoomPointerLayerHost?

    init(view: LoomView) { self.view = view; layerHost = view.renderer }

    var isAttached: Bool { view != nil }
    var reducesMotion: Bool { LoomView.input.reducesMotion }
    var framePeriod: Double { view?.frameClock?.framePeriod ?? 0 }

    func onAccessibilityChange(_ action: @escaping () -> Void) -> LoomEventMonitor? {
        LoomView.input.onAccessibilityChange(action)
    }

    func startFrames(_ tick: @escaping (Double) -> Void) -> () -> Void {
        guard let view else { return {} }
        return view.trust == .untrusted ? view.loomFrames(maxFps: LoomPointerHostPlan.untrustedMaxFPS, tick) : view.loomScrollFrames(tick)
    }

    func commit(disablingActions: Bool, _ changes: () -> Void) {
        LoomFrameCommit.frame(bracket: true) {
            if disablingActions { LoomLayerTransaction.disableActions() }
            changes()
        }
    }

    func contentPoint(_ point: CGPoint, in element: Element) -> CGPoint? { view?.drawnContentPoint(point, in: element) }

    func metrics(of layer: LoomLayer) -> (size: CGSize, scale: CGFloat) {
        (size: layer.bounds.size, scale: layer.contentsScale)
    }

    func posesChanged() { view?.pointerPosesChanged() }

    func apply(_ binding: LoomPointerBinding, throttled: Bool) {
        guard let layer = binding.layer, let element = layer.owner else { return }
        layerHost?.applyTransform(element, layer, element.style)
        if let opacity = LoomPointerTransformsPlan.targetOpacity(hidesWithoutShift: binding.spec.hidesWithoutShift, shiftVisible: binding.shiftVisible,
                                                                  styleOpacity: Float(element.style.opacity), currentOpacity: layer.opacity) { layer.opacity = opacity }
        if let shader = layer.shader, let written = binding.writeShader(throttled: throttled) { shader.setPointerArgument(written.index, written.value) }
        if let color = binding.color, LoomPointerTransformsPlan.shouldReplaceBackgroundColor(hasColor: true, hasShader: layer.shader != nil, colorsEqual: layer.backgroundColor == color) {
            layer.backgroundColor = color
            binding.lastAppliedBackgroundColor = color
        }
    }
}

extension LoomPointerTransformDriver where Host == LoomViewPointerHost {
    convenience init(view: LoomView) {
        self.init(host: LoomViewPointerHost(view: view), frozen: view.freezesPointerTransforms, suspended: view.suspendsPointerTransforms)
    }

    func state(of layer: LoomLayer) -> LoomPointerState? { binding(of: layer).map { LoomPointerState($0.state, spec: $0.spec) } }
}

protocol LoomPointerLayerHost: LoomEffectHost {
    var pointerTransforms: LoomPointerTransforms? { get set }
    func applyTransform(_ element: Element, _ layer: LoomLayer, _ style: ElementStyle)
}

extension LoomPageLayers: LoomPointerLayerHost {
    func applyTransform(_ e: Element, _ l: LoomLayer, _ s: ElementStyle) {
        if let c = composer, let composed = c.transform(e, s, curve: s.animation > 0 ? l.curve : nil) {
            let t = CATransform3D(composed)
            LoomView.notePose(e, !CATransform3DIsIdentity(t))
            if !CATransform3DEqualToTransform(l.transform, t) {
                let animating = l.animating
                l.animating = false
                l.transform = t
                l.animating = animating
                noteHostGeometry(e, l, fresh: false)
            }
            return
        }
        let local = LoomPluginLayerPose.local(e, s, pose: true)
        LoomView.notePose(e, local != nil)
        if local == nil && l.pressTransform == nil {
            if l.modelHasTransform {
                l.transform = CATransform3DIdentity
                noteHostGeometry(e, l, fresh: false)
            }
            return
        }
        var t = local ?? CATransform3DIdentity
        if let press = l.pressTransform { t = CATransform3DConcat(t, press) }
        guard !CATransform3DEqualToTransform(l.transform, t) else { return }
        l.transform = t
        noteHostGeometry(e, l, fresh: false)
    }
}
