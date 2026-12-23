#if (DEBUG || LOOM_BENCH) && os(macOS)
import AppKit
import LoomCoreAnimation

final class GPUIRingDrawing: GPUIDrawing {
    let side: CGFloat
    let ring: GPUIRing
    private let scale: CGFloat
    private(set) lazy var picture: CGImage? = draw()

    init(_ ring: GPUIRing, side: CGFloat, scale: CGFloat) {
        self.ring = ring
        self.side = side
        self.scale = scale
    }

    func natural(contentsScale: CGFloat) -> CGSize { CGSize(width: side, height: side) }

    private func draw() -> CGImage? {
        let colors = [ring.top, ring.bottom].map(GPUIColor.unpacked) as CFArray
        guard let gradient = CGGradient(colorsSpace: LoomRasterSpace.sRGB, colors: colors, locations: nil) else { return nil }
        return LoomRaster.image(in: ring.rect, scale: scale, space: LoomRasterSpace.sRGB) { context in
            let center = CGPoint(x: ring.rect.midX, y: ring.rect.midY), radius = CGFloat(ring.radius)
            for arc in ring.arcs where arc.length > 0 {
                let start = CGFloat(arc.start)
                context.move(to: CGPoint(x: center.x + radius * cos(start), y: center.y + radius * sin(start)))
                context.addArc(center: center, radius: radius, startAngle: start, endAngle: start + CGFloat(arc.length), clockwise: false)
            }
            guard !context.isPathEmpty else { return }
            context.setLineWidth(CGFloat(ring.width))
            context.setLineCap(.round)
            context.replacePathWithStrokedPath()
            context.clip()
            context.drawLinearGradient(gradient, start: .zero, end: CGPoint(x: 0, y: side), options: [])
        }
    }
}

final class LoomGPUIOverlay: CALayer {
    static var enabled = ProcessInfo.processInfo.environment["LOOM_BACKEND"] == "gpui"
    private(set) var drawing: GPUIRingDrawing? { didSet { GPUIMirrorChanges.shared.touch(self, .contents) } }
    private var cancel: (() -> Void)?
    private var started = 0.0
    private var change: (time: Double, track: LoomScalarTrack)?
    private var model: LoomStrokeLayer?
    private var palette: (top: UInt32, bottom: UInt32) = (0, 0)
    private var rotation: LoomScalarTrack?
    private var trim: LoomScalarTrack?
    private var failure: String?

    override func action(forKey event: String) -> CAAction? { NSNull() }
    deinit { cancel?() }

    private func unsupported(_ reason: String) {
        if failure != reason { NSLog("Loom GPUI unsupported: %@", reason) }
        failure = reason
        drawing = nil
        borderColor = NSColor.magenta.cgColor
        borderWidth = 2
        cancel?()
        cancel = nil
    }

    func apply(_ next: LoomStrokeLayer, paint: LoomLinearGradient<[CGColor]>, scale: CGFloat,
               rotation: LoomScalarTrack, trim: LoomScalarTrack?, animated: Bool, view: LoomView?) {
        frame = next.bounds.cgRect
        contentsScale = scale
        let side = (bounds.width * scale).rounded()
        guard (1...1024).contains(side), bounds.width == bounds.height, next.stroke.rect.size.width > 0,
              next.stroke.rect.width == next.stroke.rect.height, next.stroke.rect.midX == bounds.midX, next.stroke.rect.midY == bounds.midY,
              next.stroke.width >= 0, next.stroke.width <= bounds.width else {
            unsupported("circular stroke outside 1...1024 pixels")
            return
        }
        guard paint.start == .zero, paint.end == .init(x: 0, y: 1), paint.colors.count == 2 else {
            unsupported("expected a vertical two-stop gradient, got \(paint.colors.count) stops")
            return
        }
        let now = LoomFrameCommit.transaction.targetTime ?? (view?.frameClock?.manual == true ? view?.frameClock?.frameTarget : nil) ?? CACurrentMediaTime()
        if model == nil || next.replicas != model?.replicas || failure != nil {
            started = now
            change = nil
        } else if let old = model, next.end != old.end {
            let from = end(at: now, default: old.end)
            change = animated ? (now, LoomScalarTrack(.strokeEnd, .tween(from, next.end), duration: 0.3, curve: .easeInOut)) : nil
        }
        failure = nil
        borderWidth = 0
        model = next
        palette = (GPUIColor.packed(paint.colors[0]), GPUIColor.packed(paint.colors[1]))
        self.rotation = rotation
        self.trim = trim
        if cancel == nil {
            cancel = view?.loomFrames(maxFps: 0) { [weak self] _ in
                self?.draw(at: LoomFrameCommit.transaction.targetTime ?? CACurrentMediaTime())
            }
        }
        draw(at: now)
    }

    private func end(at time: Double, default value: Double) -> Double {
        guard let change else { return value }
        return change.track.sample(elapsed: time - change.time) ?? value
    }

    private func draw(at time: Double) {
        guard failure == nil, let model, let angle = rotation?.sample(elapsed: time - started) else { return }
        let copies = model.replicas
        let end = end(at: time, default: model.end)
        let frame = LoomAnimationTransaction(targetTime: time)
        let arcs = (0..<(copies?.count ?? 1)).map { i -> GPUIRing.Arc in
            let elapsed = frame.elapsed(since: started, replica: i, delay: copies?.delay ?? 0) ?? 0
            let start = trim?.sample(elapsed: elapsed) ?? 0
            let turn = angle + Double(i) * (copies?.step ?? 0)
            return .init(start: Float(turn + start * 2 * .pi), length: Float(max(0, end - start) * 2 * .pi))
        }
        let ring = GPUIRing(rect: bounds, radius: Float(model.stroke.rect.width / 2), width: Float(model.stroke.width),
                            top: palette.top, bottom: palette.bottom, arcs: arcs)
        drawing = GPUIRingDrawing(ring, side: bounds.width, scale: contentsScale)
    }

    override func render(in context: CGContext) {
        guard let picture = drawing?.picture else { return super.render(in: context) }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        contents = picture
        super.render(in: context)
        contents = nil
        CATransaction.commit()
    }
}
#endif
