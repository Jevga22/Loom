import LoomCore
import QuartzCore

public enum LoomRevealMotion {
    public static let key = "reveal"
    public static let duration: Double = LoomSlideMotion.stripDuration
    public static let far = LoomTiming.bezier(0.5, 1.0 + 0.4 / 3.0, 1.0, 1.0)
    public static let flashName = "loom.reveal.flash"

    public static func spring(_ keyPath: String) -> CASpringAnimation {
        let a = CASpringAnimation(keyPath: keyPath)
        a.mass = LoomSlideMotion.mass
        a.stiffness = LoomSlideMotion.stiffness
        a.damping = LoomSlideMotion.damping
        a.initialVelocity = 0
        a.duration = LoomSlideMotion.springDuration
        a.timingFunction = CAMediaTimingFunction(name: .linear)
        return a
    }

    public static func position(near: Bool) -> CABasicAnimation {
        guard near else {
            let a = CABasicAnimation(keyPath: "position")
            a.duration = duration
            a.timingFunction = far.function
            return a
        }
        let a = spring("position")
        a.speed = Float(a.duration / duration)
        return a
    }

    public static func flash(frame: CGRect, color: CGColor?, delay: Double, in host: CALayer) -> CALayer {
        let flash = CALayer()
        flash.actions = ["position": NSNull(), "bounds": NSNull(), "opacity": NSNull(), "backgroundColor": NSNull()]
        flash.frame = frame
        flash.backgroundColor = color
        flash.opacity = 0
        flash.zPosition = 999
        flash.name = flashName
        host.addSublayer(flash)
        let a = spring("opacity")
        a.fromValue = 0
        a.toValue = 0.5
        a.autoreverses = true
        a.isRemovedOnCompletion = true
        a.fillMode = .forwards
        if delay > 0 {
            a.beginTime = flash.convertTime(CACurrentMediaTime(), from: nil) + delay
            a.fillMode = .both
        }
        a.delegate = LoomAnimationCompletion { [weak flash] _ in flash?.removeFromSuperlayer() }
        flash.add(a, forKey: "opacity")
        return flash
    }

    public static func pulse(_ layer: CALayer, since: TimeInterval) {
        let a = spring("opacity")
        a.fromValue = layer.presentation()?.opacity ?? layer.opacity
        a.toValue = 0.5
        a.autoreverses = true
        a.beginTime = layer.convertTime(since, from: nil)
        layer.add(a, forKey: flashName)
    }

    public static func removeFlashes(in layer: CALayer) {
        layer.sublayers?.filter { $0.name == flashName }.forEach { $0.removeFromSuperlayer() }
    }
}

public struct LoomVectorLayerKey: Hashable {
    public let digest: UInt64
    public let width: Int
    public let height: Int
    public let current: UInt32
    public let tint: UInt32

    public init(digest: UInt64, width: Int, height: Int, current: UInt32, tint: UInt32) {
        self.digest = digest
        self.width = width
        self.height = height
        self.current = current
        self.tint = tint
    }
}

public final class LoomVectorLayer: CALayer {
    public var drawnKey: LoomVectorLayerKey?
    public var drawnStrokeStyle = ""
    public var builtLayers = false
    public var strokeLayers: [CAShapeLayer] = []
    public var layerCount = 0

    public override func action(forKey event: String) -> CAAction? { NSNull() }

    public func clear() {
        sublayers?.forEach { $0.removeFromSuperlayer() }
        strokeLayers = []
        layerCount = 0
        builtLayers = false
    }
}

public final class VectorShapeLayer: CAShapeLayer {
    public override func action(forKey event: String) -> CAAction? { NSNull() }
}

public final class VectorPlainLayer: CALayer {
    public override func action(forKey event: String) -> CAAction? { NSNull() }
}

public final class VectorGradientLayer: CAGradientLayer {
    public override func action(forKey event: String) -> CAAction? { NSNull() }
}

public enum LoomVectorLayerTools {
    private static func lineCap(_ name: String) -> CAShapeLayerLineCap {
        switch name {
        case "round": return .round
        case "square": return .square
        default: return .butt
        }
    }

    private static func lineJoin(_ name: String) -> CAShapeLayerLineJoin {
        switch name {
        case "round": return .round
        case "bevel": return .bevel
        default: return .miter
        }
    }

    public static func setEdges(_ layer: CALayer, hard: Bool) {
        let edges: CAEdgeAntialiasingMask = hard ? [] : [.layerLeftEdge, .layerRightEdge, .layerBottomEdge, .layerTopEdge]
        if layer.edgeAntialiasingMask != edges { layer.edgeAntialiasingMask = edges }
    }

    public static func makePlain(bounds: CGRect) -> VectorPlainLayer {
        let layer = VectorPlainLayer()
        layer.frame = bounds
        layer.allowsGroupOpacity = true
        return layer
    }

    public static func makeShape(bounds: CGRect, path: CGPath?, fillColor: CGColor?, evenOdd: Bool) -> VectorShapeLayer {
        let layer = VectorShapeLayer()
        layer.frame = bounds
        layer.path = path
        layer.fillRule = evenOdd ? .evenOdd : .nonZero
        layer.fillColor = fillColor
        return layer
    }

    public static func makeStroke(
        bounds: CGRect,
        path: CGPath,
        width: CGFloat,
        cap: Int,
        join: Int,
        overrideCap: String,
        overrideJoin: String,
        miterLimit: CGFloat,
        dash: [NSNumber]?,
        dashPhase: CGFloat
    ) -> (layer: VectorShapeLayer, isMiterJoin: Bool) {
        let layer = VectorShapeLayer()
        layer.frame = bounds
        layer.path = path
        layer.fillColor = nil
        layer.lineWidth = width
        layer.lineCap = overrideCap.isEmpty ? [CAShapeLayerLineCap.butt, .round, .square][cap] : lineCap(overrideCap)
        layer.lineJoin = overrideJoin.isEmpty ? [CAShapeLayerLineJoin.miter, .round, .bevel][join] : lineJoin(overrideJoin)
        layer.miterLimit = miterLimit
        if let dash {
            layer.lineDashPattern = dash
            layer.lineDashPhase = dashPhase
        }
        return (layer, layer.lineJoin == .miter)
    }

    public static func strokeExtent(path: CGPath, layer: VectorShapeLayer) -> CGRect {
        let cap: CGLineCap = layer.lineCap == .round ? .round : layer.lineCap == .square ? .square : .butt
        let join: CGLineJoin = layer.lineJoin == .round ? .round : layer.lineJoin == .bevel ? .bevel : .miter
        return path.copy(strokingWithWidth: layer.lineWidth, lineCap: cap, lineJoin: join, miterLimit: layer.miterLimit).boundingBoxOfPath
    }

    public static func makeGradient(
        bounds: CGRect,
        transform: CGAffineTransform,
        colors: [CGColor],
        offsets: [Float],
        radial: Bool,
        start: CGPoint,
        end: CGPoint
    ) -> VectorGradientLayer {
        let layer = VectorGradientLayer()
        layer.anchorPoint = .zero
        layer.bounds = bounds
        layer.position = .zero
        layer.setAffineTransform(transform)
        layer.colors = colors
        layer.locations = offsets.map { NSNumber(value: $0) }
        layer.type = radial ? .radial : .axial
        layer.startPoint = start
        layer.endPoint = end
        return layer
    }

    public static func addSublayer(_ child: LoomHostLayer, to parent: LoomHostLayer) {
        guard let c = child.appKitLayer, let p = parent.appKitLayer else { return }
        p.addSublayer(c)
    }

    public static func setMask(_ mask: LoomHostLayer?, on layer: LoomHostLayer) {
        layer.appKitLayer?.mask = mask?.appKitLayer
    }

    public static func setBitmap(_ host: LoomVectorLayer, image: CGImage?, scale: CGFloat) {
        host.contentsScale = scale
        host.contentsGravity = .resize
        host.contents = image
    }

    public static func hasTrimmedStroke(_ host: LoomVectorLayer) -> Bool {
        guard let first = host.strokeLayers.first else { return false }
        return first.strokeStart != 0 || first.strokeEnd != 1
    }

    public static func applyStrokeTrim(on layers: [CAShapeLayer], start: CGFloat, end: CGFloat, curve: LoomCurve?) {
        for layer in layers {
            if let curve {
                let p = layer.presentation() ?? layer
                if p.strokeStart != start { layer.add(curve.animation(keyPath: "strokeStart", from: p.strokeStart), forKey: "strokeStart") }
                if p.strokeEnd != end { layer.add(curve.animation(keyPath: "strokeEnd", from: p.strokeEnd), forKey: "strokeEnd") }
            }
            layer.strokeStart = start
            layer.strokeEnd = end
        }
    }
}
