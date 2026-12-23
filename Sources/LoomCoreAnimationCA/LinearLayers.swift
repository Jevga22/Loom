import Foundation
import LoomCore
import QuartzCore

public final class LoomLinearLayer: CALayer {
    public private(set) var appliedFrame = CGRect.zero
    public private(set) var appliedRadius: CGFloat = 0

    public static func plain(delegate: CALayerDelegate) -> LoomLinearLayer {
        let layer = LoomLinearLayer()
        layer.anchorPoint = .zero
        layer.delegate = delegate
        return layer
    }

    public static func track(delegate: CALayerDelegate) -> LoomLinearLayer {
        let layer = plain(delegate: delegate)
        layer.edgeAntialiasingMask = []
        layer.masksToBounds = true
        layer.isOpaque = true
        layer.loomContinuousCorners = true
        return layer
    }

    public static func time() -> Double { CACurrentMediaTime() }

    public override func setNeedsLayout() {}

    public func place(_ frame: CGRect) {
        let previous = appliedFrame
        guard previous != frame else { return }
        appliedFrame = frame
        if previous.origin != frame.origin { position = frame.origin }
        if previous.size != frame.size { bounds = CGRect(origin: .zero, size: frame.size) }
    }

    public func round(_ radius: CGFloat) {
        guard appliedRadius != radius else { return }
        appliedRadius = radius
        cornerRadius = radius
    }

    public func show(_ image: CGImage, scale: CGFloat) {
        contents = image
        contentsScale = scale
        bounds = CGRect(x: 0, y: 0, width: CGFloat(image.width) / max(1, scale), height: CGFloat(image.height) / max(1, scale))
        appliedFrame.size = bounds.size
    }

    public func slide(from origin: CGPoint, curve: LoomCurve, key: String) {
        let animation = CABasicAnimation(keyPath: "position")
        animation.fromValue = NSValue(point: origin)
        animation.toValue = NSValue(point: position)
        animation.duration = 0.2
        animation.timingFunction = Self.timing(curve)
        add(animation, forKey: key)
    }

    public func play(_ keyPath: String, from: Any, to: Any, duration: Double, begin: Double?, offset: Double, speed: Float, key: String) {
        let animation = CABasicAnimation(keyPath: keyPath)
        animation.fromValue = from
        animation.toValue = to
        animation.duration = duration
        animation.fillMode = .both
        animation.speed = speed
        animation.timeOffset = offset
        animation.isAdditive = false
        if let begin { animation.beginTime = begin }
        add(animation, forKey: key)
    }

    private static func timing(_ curve: LoomCurve) -> CAMediaTimingFunction {
        switch curve.kind {
        case let .timing(name): return curve.timingFunction(name)
        case let .bezier(x1, y1, x2, y2): return CAMediaTimingFunction(controlPoints: Float(x1), Float(y1), Float(x2), Float(y2))
        case .spring: return CAMediaTimingFunction(name: .linear)
        }
    }
}
