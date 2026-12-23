import AppKit
import IOSurface
import LoomCore
import Metal

enum LoomGlassSegmentedText {
    static let font = NSFont.systemFont(ofSize: CGFloat(MetalGlassSegmentedLayout.fontSize))

    static func advance(_ s: String) -> Double {
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: s, attributes: [.font: font]))
        return CTLineGetTypographicBounds(line, nil, nil, nil)
    }

    static func layout(_ labels: [String], size: MetalGlassSegmentSize) -> MetalGlassSegmentedLayout {
        MetalGlassSegmentedLayout(labels: labels, advances: labels.map(advance), size: size)
    }
}

struct LoomGlassVibrant {
    var matrix: [Double]
    var clamp: Double = 1
    var opacity: Double = 1
    var shape: (CGRect, Double)?
    var mask: (MTLTexture, CGRect)?
    var clip: (CGRect, Double)?
    var knock: (CGRect, Double)?
    var boxShadow: (CGPoint, Double)?
    var shadowBaseSide: Double?
    var offscreen8 = false
    var glow = false
    var direct = false

    static func cloneNeedsOffscreen(_ box: CGRect, lens: CGRect, radius: Double) -> Bool {
        MetalGlassVibrant.cloneNeedsOffscreen(box, lens: lens, radius: radius)
    }

    static func offset(_ o: Double) -> [Double] { MetalGlassVibrant.offset(o) }

    var core: MetalGlassVibrant {
        MetalGlassVibrant(matrix: matrix, clamp: clamp, opacity: opacity, shape: shape, mask: mask?.1, clip: clip, knock: knock,
                          boxShadow: boxShadow, shadowBaseSide: shadowBaseSide, offscreen8: offscreen8, glow: glow, direct: direct)
    }
}

extension LoomGlassVibrant {
    init(_ v: MetalGlassVibrant) {
        self.init(matrix: v.matrix, clamp: v.clamp, opacity: v.opacity, shape: v.shape, clip: v.clip, knock: v.knock, boxShadow: v.boxShadow,
                  shadowBaseSide: v.shadowBaseSide, offscreen8: v.offscreen8, glow: v.glow, direct: v.direct)
    }
}

@available(macOS 10.14, *)
extension LoomMetalGlassPipelines {
    func clipped(_ cb: MTLCommandBuffer, _ out: MTLTexture, plan: LoomMetalGlassGroup.Plan) -> MTLTexture? {
        guard let src = snapshot(cb, out, role: "control.clipsrc"), let dst = cached("control.clipped", out.width, out.height, out.pixelFormat),
              let state = pipeline("canvas_vert", "gc_clip_frag", out.pixelFormat, blend: false) else { return nil }
        let u = MetalGlassPacker.pack(scene: plan.shader, capture: plan.pyramid.geometry)
        let rp = MTLRenderPassDescriptor()
        rp.colorAttachments[0].texture = dst
        rp.colorAttachments[0].loadAction = .dontCare
        rp.colorAttachments[0].storeAction = .store
        guard let enc = cb.makeRenderCommandEncoder(descriptor: rp) else { return nil }
        enc.setRenderPipelineState(state)
        enc.setVertexBytes(u, length: u.count * 4, index: 1)
        enc.setFragmentBytes(u, length: u.count * 4, index: 1)
        enc.setFragmentTexture(src, index: 0)
        enc.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
        enc.endEncoding()
        return dst
    }

    func controlPass(_ cb: MTLCommandBuffer, _ out: MTLTexture, _ fragment: String, canvas: CGSize, params: [Float], texture: MTLTexture?,
                     texture1: MTLTexture? = nil, uniforms: [Float]? = nil) -> Bool {
        let fetchFree = !framebufferFetch && LoomMetalGlassPipelines.fetchFree.contains(fragment)
        var fb: MTLTexture?
        if fetchFree {
            fb = snapshot(cb, out, role: "control.fb")
            if fb == nil { return false }
        }
        guard let state = pipeline("gc_vert", fetchFree ? fragment + "_tex" : fragment, out.pixelFormat, blend: false) else { return false }
        let rp = MTLRenderPassDescriptor()
        rp.colorAttachments[0].texture = out
        rp.colorAttachments[0].loadAction = .load
        rp.colorAttachments[0].storeAction = .store
        guard let enc = cb.makeRenderCommandEncoder(descriptor: rp) else { return false }
        enc.setRenderPipelineState(state)
        let c = gcC(CGSize(width: canvas.width, height: canvas.height))
        enc.setVertexBytes(c, length: c.count * 4, index: 1)
        enc.setFragmentBytes(params, length: params.count * 4, index: 2)
        if let uniforms { enc.setFragmentBytes(uniforms, length: uniforms.count * 4, index: 3) }
        if let texture { enc.setFragmentTexture(texture, index: 0) }
        if let texture1 { enc.setFragmentTexture(texture1, index: 1) }
        if let fb { enc.setFragmentTexture(fb, index: 6) }
        enc.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
        enc.endEncoding()
        return true
    }

    static func layerOpacity(_ o: Double) -> Double { MetalGlassVibrant.layerOpacity(o) }

    func vibrant(_ cb: MTLCommandBuffer, _ out: MTLTexture, _ v: LoomGlassVibrant, canvas: CGSize, scale: Double, gamma: Double) -> Bool {
        let p = v.core.parameters(canvas: canvas, scale: scale, gamma: gamma)
        if v.glow && !v.direct {
            guard let snap = snapshot(cb, out, role: "control.glowsnap"), let off = cached("control.glowoff", out.width, out.height, out.pixelFormat),
                  let state = pipeline("gc_vert", "gc_vibrant_off_frag", out.pixelFormat, blend: false) else { return false }
            let rp = MTLRenderPassDescriptor()
            rp.colorAttachments[0].texture = off
            rp.colorAttachments[0].loadAction = .clear
            rp.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
            rp.colorAttachments[0].storeAction = .store
            guard let enc = cb.makeRenderCommandEncoder(descriptor: rp) else { return false }
            enc.setRenderPipelineState(state)
            let c = gcC(CGSize(width: canvas.width, height: canvas.height))
            enc.setVertexBytes(c, length: c.count * 4, index: 1)
            enc.setFragmentBytes(p, length: p.count * 4, index: 2)
            if let m = v.mask?.0 { enc.setFragmentTexture(m, index: 0) }
            enc.setFragmentTexture(snap, index: 1)
            enc.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
            enc.endEncoding()
            return overPass(cb, out, "gc_over_frag", canvas: canvas, params: [], texture: off)
        }
        return controlPass(cb, out, "gc_vibrant_frag", canvas: canvas, params: p, texture: v.mask?.0)
    }
}

final class LoomGlassLabelRaster {
    private var cache: [String: MTLTexture] = [:]
    private var coverages: [String: GlassProgramMask] = [:]

    func coverage(_ text: String, origin: CGPoint, scale s: Double, light: Bool) -> GlassProgramMask? {
        guard let r = raster(text, origin: origin, scale: s, k: 1, light: light) else { return nil }
        if var kept = coverages[r.key] {
            kept.rect = r.rect
            return kept
        }
        guard let coverage = r.draw()?.loomCoverage else { return nil }
        let mask = GlassProgramMask(coverage: coverage, width: r.width, height: r.height, rect: r.rect)
        if coverages.count > 256 { coverages.removeAll() }
        coverages[r.key] = mask
        return mask
    }

    private struct Raster {
        let key: String
        let width: Int
        let height: Int
        let rect: CGRect
        let draw: () -> CGContext?
    }

    func mask(_ text: String, origin: CGPoint, scale s: Double, k: Double, light: Bool, device: MTLDevice) -> (MTLTexture, CGRect)? {
        guard let r = raster(text, origin: origin, scale: s, k: k, light: light) else { return nil }
        if let t = cache[r.key] { return (t, r.rect) }
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .r8Unorm, width: r.width, height: r.height, mipmapped: false)
        d.usage = [.shaderRead]
        d.storageMode = .shared
        guard let ctx = r.draw(), let data = ctx.data, let tex = device.makeTexture(descriptor: d) else { return nil }
        tex.replace(region: MTLRegionMake2D(0, 0, r.width, r.height), mipmapLevel: 0, withBytes: data, bytesPerRow: ctx.bytesPerRow)
        if cache.count > 256 { cache.removeAll() }
        cache[r.key] = tex
        return (tex, r.rect)
    }

    private func raster(_ text: String, origin: CGPoint, scale s: Double, k: Double, light: Bool) -> Raster? {
        let color = light ? CGColor(gray: 1, alpha: 1) : CGColor(gray: 0, alpha: 1)
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [.font: LoomGlassSegmentedText.font, .foregroundColor: color]))
        let adv = CTLineGetTypographicBounds(line, nil, nil, nil)
        let left = (origin.x - 2 * k) * s, top = (origin.y - 14 * k) * s
        let px0 = floor(left), py0 = floor(top)
        let w = Int(ceil((adv + 4) * k * s)) + 2, h = Int(ceil(19 * k * s)) + 2
        let gx = origin.x * s - px0, gyTop = origin.y * s - py0
        let key = "\(light)|\(text)|\(w)x\(h)|\(Int((gx * 64).rounded()))|\(Int((gyTop * 64).rounded()))|\(Int((k * 1e4).rounded()))|\(s)"
        let rect = CGRect(x: px0 / s, y: py0 / s, width: Double(w) / s, height: Double(h) / s)
        guard w > 0, h > 0, w < 8192, h < 8192 else { return nil }
        return Raster(key: key, width: w, height: h, rect: rect) {
            guard let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w, space: CGColorSpaceCreateDeviceGray(),
                                      bitmapInfo: CGImageAlphaInfo.alphaOnly.rawValue) else { return nil }
            ctx.setAllowsAntialiasing(true)
            ctx.setShouldAntialias(true)
            ctx.setAllowsFontSmoothing(true)
            ctx.setShouldSmoothFonts(true)
            ctx.setAllowsFontSubpixelPositioning(true)
            ctx.setShouldSubpixelPositionFonts(true)
            ctx.setAllowsFontSubpixelQuantization(true)
            ctx.setShouldSubpixelQuantizeFonts(true)
            ctx.translateBy(x: gx, y: Double(h) - gyTop)
            ctx.scaleBy(x: k * s, y: k * s)
            ctx.textPosition = .zero
            CTLineDraw(line, ctx)
            return ctx
        }
    }
}

struct LoomGlassSegmentedFrame {
    var layout: MetalGlassSegmentedLayout
    var state: MetalGlassSegmentedLens.State
    var dark: Bool
    var key: Bool
    var origin: CGPoint

    var core: GlassProgramSegmented { GlassProgramSegmented(layout: layout, state: state, dark: dark, key: key, origin: origin) }
    var pillOffset: Double { core.pillOffset }
    var labelOffset: Double { core.labelOffset }
}

enum LoomGlassSegmentedScenes {
    private static var cache: [String: MetalGlassScene] = [:]

    static func scene(_ name: String) -> MetalGlassScene? {
        if let s = cache[name] { return s }
        let s = MetalGlassControlScenes.scene(name)
        cache[name] = s
        return s
    }

    static func platter(_ size: MetalGlassSegmentSize, dark: Bool, key: Bool) -> MetalGlassScene? {
        scene("\(size.rawValue)_\(dark ? "dark" : "light")_\(key ? "key" : "nonkey")")
    }

    static func lens(frame: CGRect, canvas: [Double], scale: Double) -> MetalGlassScene? {
        MetalGlassControlScenes.lens(frame: frame, canvas: canvas, scale: scale)
    }
}

@available(macOS 10.14, *)
final class LoomGlassSegmentedRenderer {
    static let shared = LoomGlassSegmentedRenderer()
    let labels = LoomGlassLabelRaster()
    static let pad: Double = 12

    func plan(_ f: LoomGlassSegmentedFrame, canvas: [Double], scale: Double, gamma: Double) -> (LoomMetalGlassGroup.Plan, MetalGlassScene)? {
        guard let base = LoomGlassSegmentedScenes.platter(f.layout.size, dark: f.dark, key: f.key),
              let made = f.core.plan(platter: base, canvas: canvas, scale: scale, gamma: gamma) else { return nil }
        return (LoomMetalGlassGroup.Plan(made.plan), made.platter)
    }

    func encode(_ f: LoomGlassSegmentedFrame, plan: LoomMetalGlassGroup.Plan, pipelines: LoomMetalGlassPipelines, source: MTLTexture,
                out: MTLTexture, commandBuffer cb: MTLCommandBuffer) -> Bool {
        let l = f.layout, st = f.state, s = plan.scene.scale
        let gamma = plan.scene.renderOptions.targetGamma
        let o = f.origin
        let canvas = CGSize(width: plan.root.canvas[0], height: plan.root.canvas[1])
        let saved = pipelines.gcOrigin
        pipelines.gcOrigin = [Float(plan.originPixels[0]), Float(plan.originPixels[1]), Float(s)]
        defer { pipelines.gcOrigin = saved }
        let size = l.controlSize
        let fs = st.platter.scale
        let cc = CGPoint(x: o.x + size.width / 2, y: o.y + size.height / 2)
        func pt(_ p: CGPoint) -> CGPoint { CGPoint(x: cc.x + fs * (p.x - size.width / 2), y: cc.y + fs * (p.y - size.height / 2)) }
        func rect(_ r: CGRect) -> CGRect {
            let a = pt(r.origin)
            return CGRect(x: a.x, y: a.y, width: r.width * fs, height: r.height * fs)
        }
        let pr = rect(CGRect(origin: .zero, size: size))
        let lens = rect(st.rect)
        let lensR = Double(lens.height) / 2
        let ss = st.lensScale
        let stretched = abs(ss.width - 1) > 1e-5 || abs(ss.height - 1) > 1e-5
        let lensLocal = stretched ? CGRect(x: lens.minX, y: lens.minY, width: lens.width / ss.width, height: lens.height / ss.height) : lens
        let labelM = LoomGlassVibrant.offset(f.labelOffset)
        let device = pipelines.device
        let lk = fs
        let lensK = CGRect(x: lensLocal.minX / lk, y: lensLocal.minY / lk, width: lensLocal.width / lk, height: lensLocal.height / lk)
        let ax = (f.origin.x.rounded(.down) + f.origin.x + size.width) / 2
        func labelMask(_ i: Int, k: Double, content: Bool = true) -> (MTLTexture, CGRect)? {
            let box = l.labelTextBox(i)
            var g = CGPoint(x: box.minX + 1, y: box.minY + 10.75)
            if k != 1 {
                let c = CGPoint(x: box.midX, y: box.midY)
                g = CGPoint(x: c.x + k * (g.x - c.x), y: c.y + k * (g.y - c.y))
            }
            let at = CGPoint(x: g.x + o.x, y: g.y + o.y)
            guard let (t, r) = labels.mask(l.labels[i], origin: at, scale: s, k: k, light: f.dark, device: device) else { return nil }
            let m = rect(CGRect(x: r.minX - o.x, y: r.minY - o.y, width: r.width, height: r.height))
            guard content else { return (t, m) }
            return (t, CGRect(x: ax + fs * (r.minX - ax), y: m.minY, width: m.width, height: m.height))
        }
        func cloneMask(_ i: Int, k: Double) -> (MTLTexture, CGRect)? {
            guard let (t, r) = labelMask(i, k: 1, content: false) else { return nil }
            let c = pt(l.cloneAnchor(i))
            return (t, CGRect(x: c.x + k * (r.minX - c.x), y: c.y + k * (r.minY - c.y), width: r.width * k, height: r.height * k))
        }
        let platterDone = pipelines.encode(plan, source: source, out: out, commandBuffer: cb) { cb in
            if st.lifted && st.p > 0,
               var ds = LoomGlassSegmentedScenes.lens(frame: lensK, canvas: [Double(canvas.width / lk), Double(canvas.height / lk)], scale: s * lk) {
                guard let pc = pipelines.clipped(cb, out, plan: plan), let snap = pipelines.snapshot(cb, out, role: "control.snap") else { return false }
                ds.elements[0].gradientOvalization = 0.5
                if stretched { ds.shapeTransform = [Double(lens.minX / lk), Double(lens.minY / lk), Double(ss.width), Double(ss.height)] }
                let d: [Float] = [Float(lens.minX * s), Float(lens.minY * s), Float(lens.maxX * s), Float(lens.maxY * s),
                                  Float(l.size.displacementHeight), Float(9 * st.p * s * lk), Float(lk)]
                ds.originPx = [Double(plan.originPixels[0]), Double(plan.originPixels[1])]
                guard pipelines.controlPass(cb, out, "gc_displace_native_frag", canvas: canvas, params: d, texture: snap, texture1: pc,
                                            uniforms: MetalGlassPacker.pack(scene: ds, capture: plan.pyramid.geometry)) else { return false }
            }
            let pillOp = st.lifted ? LoomMetalGlassPipelines.layerOpacity(1 - st.p) : 1
            if pillOp > 0 {
                for _ in 0..<max(1, st.pillLayers) {
                    if !pipelines.vibrant(cb, out, LoomGlassVibrant(matrix: LoomGlassVibrant.offset(f.pillOffset), opacity: pillOp, shape: (lens, lensR),
                                                                    clip: (pr, Double(pr.height) / 2)),
                                          canvas: canvas, scale: s, gamma: gamma) { return false }
                }
            }
            if !st.lifted, l.count > st.selected, let m = labelMask(st.selected, k: 1),
               !pipelines.vibrant(cb, out, LoomGlassVibrant(matrix: labelM, mask: m), canvas: canvas, scale: s, gamma: gamma) { return false }
            for i in 0..<l.count {
                guard let m = labelMask(i, k: 1) else { continue }
                var v = LoomGlassVibrant(matrix: labelM, mask: m, knock: (lens, lensR))
                v.offscreen8 = true
                if !pipelines.vibrant(cb, out, v, canvas: canvas, scale: s, gamma: gamma) { return false }
            }
            return LoomGlassSegmentedRenderer.glows(st.platter, shape: pr, map: pt, scale: fs, pipelines: pipelines, cb: cb, out: out, canvas: canvas, s: s, gamma: gamma, dark: f.dark)
        }
        guard platterDone else { return false }
        guard st.lifted else { return true }
        for i in 0..<l.count {
            guard let m = cloneMask(i, k: st.labelScale) else { continue }
            let k = st.labelScale, c = pt(l.cloneAnchor(i)), tb = rect(l.labelTextBox(i))
            let box = CGRect(x: c.x + k * (tb.minX - c.x), y: c.y + k * (tb.minY - c.y), width: tb.width * k, height: tb.height * k)
            var v = LoomGlassVibrant(matrix: labelM, mask: m, clip: (lens, lensR))
            v.offscreen8 = st.clonesGrouped || LoomGlassVibrant.cloneNeedsOffscreen(box, lens: lens, radius: lensR)
            if !pipelines.vibrant(cb, out, v, canvas: canvas, scale: s, gamma: gamma) { return false }
        }
        if st.p > 0, let ls = LoomGlassSegmentedScenes.lens(frame: lensK,
                                                            canvas: plan.root.canvas.map { $0 / lk }, scale: s * lk) {
            var lensScene = ls
            if stretched {
                lensScene.shapeTransform = [Double(lens.minX / lk), Double(lens.minY / lk), Double(ss.width), Double(ss.height)]
            }
            lensScene.renderOptions.targetGamma = gamma
            var base = plan
            base.canvas = CGRect(x: plan.canvas.minX / lk, y: plan.canvas.minY / lk, width: plan.canvas.width / lk, height: plan.canvas.height / lk)
            let lensPlan = LoomMetalGlassGroup.plan(lensScene, sharing: base)
            let z = MetalGlassPress.lensSourceSize(lens: lens, scale: s)
            guard pipelines.encode(lensPlan, source: out, out: out, commandBuffer: cb, foregroundAspect: Double(z.width / z.height), layerOpacity: LoomMetalGlassPipelines.layerOpacity(st.p)) else { return false }
        }
        return true
    }

    func program(_ builder: GlassProgramBuilder, frame f: LoomGlassSegmentedFrame, plan: LoomMetalGlassGroup.Plan) -> Bool {
        let masks = f.layout.labels.indices.map { i -> GlassProgramMask? in
            let at = GlassProgramSegmented.labelBaseline(f.layout, index: i)
            return labels.coverage(f.layout.labels[i], origin: CGPoint(x: at.x + f.origin.x, y: at.y + f.origin.y), scale: plan.scene.scale, light: f.dark)
        }
        return builder.segmented(f.core, plan: plan.core, labels: masks)
    }

    static let visibleGlow = 1e-4

    static func glows(_ g: MetalGlassPress.State, shape pr: CGRect, map: (CGPoint) -> CGPoint, scale fs: Double, pipelines: LoomMetalGlassPipelines,
                      cb: MTLCommandBuffer, out: MTLTexture, canvas: CGSize, s: Double, gamma: Double, radius: Double? = nil, dark: Bool = false) -> Bool {
        for v in MetalGlassVibrant.glows(g, shape: pr, map: map, scale: fs, radius: radius, dark: dark)
        where !pipelines.vibrant(cb, out, LoomGlassVibrant(v), canvas: canvas, scale: s, gamma: gamma) {
            return false
        }
        return true
    }
}

final class LoomGlassSegmentedControl {
    let output = LoomMetalGlassLayer()
    weak var host: CALayer?
    private(set) var model: MetalGlassSegmentedLens
    private(set) var size: MetalGlassSegmentSize
    private(set) var labels: [String]
    var dark = false
    var key = true
    var redraw: (() -> Void)?
    var onPick: ((Int) -> Void)?
    private var link: LoomFrameLink?
    private var surfaces: [IOSurface] = []
    private var surfaceSpace = ""
    private var next = 0
    private var inFlight = 0
    private var signature: Int?
    var dirty = true
    private var appliedSelection: Int?
    private var releasedSelection: Int?
    private(set) var draws = 0
    private(set) var lastSeconds = 0.0
    private(set) var lastGPUSeconds = 0.0
    private(set) var lastCopiedLayers = 0

    init(labels: [String], size: MetalGlassSegmentSize, selected: Int) {
        self.labels = labels
        self.size = size
        model = MetalGlassSegmentedLens(layout: LoomGlassSegmentedText.layout(labels, size: size), selected: selected)
        appliedSelection = selected
        output.anchorPoint = .zero
        output.contentsGravity = .resize
        output.isGeometryFlipped = false
    }

    deinit { link?.invalidate() }

    var layout: MetalGlassSegmentedLayout { model.layout }
    var isBusy: Bool { link != nil || inFlight > 0 }
    var inFlightDraws: Int { inFlight }

    func configure(labels: [String], size: MetalGlassSegmentSize, selected: Int?, dark: Bool, key: Bool) {
        if labels != self.labels || size != self.size {
            self.labels = labels
            self.size = size
            model.setLayout(LoomGlassSegmentedText.layout(labels, size: size), selected: selected ?? model.selected)
            appliedSelection = selected
            releasedSelection = nil
            dirty = true
        }
        if self.dark != dark || self.key != key {
            self.dark = dark
            self.key = key
            dirty = true
        }
        if let selected, selected != appliedSelection {
            if selected != releasedSelection && !model.pressing {
                model.setSelected(selected, animated: appliedSelection != nil, time: receiptTime(), frames: selectionFrames)
                animate()
            }
            releasedSelection = nil
            appliedSelection = selected
        }
        dirty = true
    }

    func mount(on layer: CALayer) {
        host = layer
        if output.superlayer !== layer || layer.sublayers?.first !== output { layer.insertSublayer(output, at: 0) }
    }

    func unmount() {
        link?.invalidate()
        link = nil
        output.removeFromSuperlayer()
        output.contents = nil
        surfaces = []
        host = nil
    }

    func receiptTime() -> Double {
        if let c = LoomMetalGlass.clock {
            model.frameGrid = LoomMetalGlass.frameGrid
            if model.frameGrid != nil { model.latency.releaseStallFrames = 0 }
            if let v = LoomMetalGlass.platterPressLead { model.platterPressLead = v }
            if let v = LoomMetalGlass.hidStallRepeat { model.hidStallRepeat = v }
            return c()
        }
        model.frameGrid = LoomScreenFrames.shared.frameGrid
        return LoomScreenFrames.shared.hostTime()
    }

    func modelTime() -> Double {
        if let c = LoomMetalGlass.clock { return c() }
        model.frameGrid = LoomScreenFrames.shared.frameGrid
        return LoomScreenFrames.shared.modelTime
    }

    private var selectionFrames: Int? {
        LoomMetalGlass.clock == nil ? model.latency.animatedSelectionFrames : nil
    }

    func press(at p: CGPoint) {
        model.mouseDown(x: Double(p.x), y: Double(p.y), time: receiptTime())
        animate()
    }

    func drag(to p: CGPoint) {
        model.mouseDragged(x: Double(p.x), y: Double(p.y), time: receiptTime())
        animate()
    }

    func release(at p: CGPoint) -> Int? {
        guard model.pressing else { return nil }
        let t = receiptTime()
        model.mouseUp(x: Double(p.x), y: Double(p.y), time: t)
        let index = model.releasedSelection ?? model.selected
        releasedSelection = index
        animate()
        return index
    }

    func hover(at p: CGPoint?) {
        let t = receiptTime()
        if let p { if model.pointerMoved(x: Double(p.x), time: t) { animate() } } else if model.pointerExited(time: t) { animate() }
    }

    func select(_ index: Int, animated: Bool) {
        model.setSelected(index, animated: animated, time: receiptTime(), frames: selectionFrames)
        releasedSelection = nil
        animate()
    }

    func cancel() {
        model.cancel(time: receiptTime())
        animate()
    }

    func animate() {
        dirty = true
        redraw?()
        guard link == nil, !LoomMetalGlass.stills else { return }
        link = LoomScreenFrames.shared.link(maxFps: 0) { [weak self] _ in
            guard let self else { return }
            self.redraw?()
            if !self.model.state(at: self.modelTime()).animating, self.inFlight == 0 {
                self.link?.invalidate()
                self.link = nil
                self.dirty = true
                self.redraw?()
            }
        }
    }

    func controlFrame(in root: CALayer, live: Bool) -> CGRect? {
        guard let host else { return nil }
        let r = LoomMetalGlassGroup.rootFrame(host, in: root, live: live)
        guard r.width >= 1, r.height >= 1 else { return nil }
        let cs = layout.controlSize
        return CGRect(x: r.minX + ((r.width - cs.width) / 2).rounded(), y: r.minY + ((r.height - cs.height) / 2).rounded(), width: cs.width, height: cs.height)
    }

    func localPoint(_ p: CGPoint, hostBounds: CGRect) -> CGPoint {
        let cs = layout.controlSize
        return CGPoint(x: p.x - ((hostBounds.width - cs.width) / 2).rounded(), y: p.y - ((hostBounds.height - cs.height) / 2).rounded())
    }

    @available(macOS 10.14, *)
    func draw(root: CALayer, scale: CGFloat, background: CGColor, space: LoomMetalGlassSpace, skipped: Set<ObjectIdentifier>, still: Bool) -> Bool {
        guard let pipelines = LoomMetalGlassPipelines.shared, let host, host.superlayer != nil, !host.isHidden, let frame = controlFrame(in: root, live: !still) else {
            output.contents = nil
            return false
        }
        let t = still ? (LoomMetalGlass.clock?() ?? CACurrentMediaTime() + 10) : modelTime()
        let state = model.state(at: t)
        let f = LoomGlassSegmentedFrame(layout: layout, state: state, dark: dark, key: key, origin: frame.origin)
        let canvas = [Double(root.bounds.width), Double(root.bounds.height)]
        guard let (plan, _) = LoomGlassSegmentedRenderer.shared.plan(f, canvas: canvas, scale: Double(scale), gamma: space.gamma) else { return false }
        var h = Hasher()
        let active = LoomMetalGlassGroup.hashBackdrop(root: root, stop: host, plan: plan, skipped: skipped, into: &h)
        h.combine(space.name)
        h.combine(plan.scene)
        h.combine(layout.labels)
        h.combine(layout.size)
        h.combine(dark)
        h.combine(key)
        h.combine(state.pillLayers)
        h.combine(state.p)
        h.combine(state.rect.minX)
        h.combine(state.rect.width)
        h.combine(state.rect.height)
        h.combine(state.platter.scale)
        h.combine(state.selected)
        h.combine(state.lifted)
        h.combine(state.clonesGrouped)
        h.combine(state.lensScale.width)
        h.combine(state.lensScale.height)
        h.combine(state.platter.bigGlowOpacity > LoomGlassSegmentedRenderer.visibleGlow ? state.platter.bigGlowOpacity : 0)
        if state.platter.glowOpacity > LoomGlassSegmentedRenderer.visibleGlow {
            h.combine(state.platter.glowOpacity)
            h.combine(state.platter.glowSize)
            h.combine(state.platter.glowCenter.x)
            h.combine(state.platter.glowCenter.y)
        }
        let sig = h.finalize()
        if !still, !active, !dirty, signature == sig, output.contents != nil {
            place(plan, root: root, scale: scale, live: true)
            return false
        }
        if !still, inFlight >= 2 { return false }
        let start = CACurrentMediaTime()
        let limit = LoomLayerCopyLimit(stop: host, skipped: skipped, clip: plan.canvas)
        guard let copy = LoomLayerCopy(root, presentation: !still, limit: limit),
              let backdrop = pipelines.capture(copy, origin: plan.canvas.origin, width: plan.width, height: plan.height, scale: scale,
                                               background: background, space: space.cgSpace, owner: self) else { return false }
        lastCopiedLayers = limit.copied
        if surfaces.count < 3 || surfaces[0].width != plan.width || surfaces[0].height != plan.height || surfaceSpace != space.name {
            surfaces = (0..<3).compactMap { _ in LoomShaders.shared.makeStillTarget(width: plan.width, height: plan.height, space: space.cgSpace.copyPropertyList())?.0 }
            surfaceSpace = space.name
        }
        guard surfaces.count == 3,
              let target = pipelines.device.makeTexture(descriptor: LoomMetalGlassPipelines.surfaceDescriptor(plan.width, plan.height), iosurface: surfaces[next], plane: 0) else { return false }
        let renderer = LoomGlassSegmentedRenderer.shared
        let content: (MTLCommandBuffer, MTLTexture) -> Bool = { cb, out in
            pipelines.drawsGPUI(plan, over: out, commandBuffer: cb) { renderer.program($0, frame: f, plan: plan) }
                || renderer.encode(f, plan: plan, pipelines: pipelines, source: backdrop, out: out, commandBuffer: cb)
        }
        signature = sig
        dirty = false
        if still {
            guard let composite = pipelines.renderControl(plan, backdrop: backdrop, overlay: nil, keepComposite: true, content: content) else { return false }
            let image = LoomShaders.readBack(composite)
            output.contents = space.name == LoomMetalGlassSpace.sRGB.name ? image : image?.copy(colorSpace: space.cgSpace)
        } else {
            let surface = surfaces[next]
            next = (next + 1) % 3
            inFlight += 1
            let placed = { [weak self] in
                guard let self else { return }
                self.place(plan, root: root, scale: scale, live: true)
            }
            guard pipelines.renderControl(plan, backdrop: backdrop, overlay: target, keepComposite: false, content: content, completion: { [weak self] ok, seconds in
                guard let self else { return }
                self.inFlight -= 1
                self.lastGPUSeconds = seconds
                guard ok, self.host != nil else { return }
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                self.output.contents = surface
                placed()
                CATransaction.commit()
            }) != nil else {
                inFlight -= 1
                return false
            }
        }
        draws += 1
        lastSeconds = CACurrentMediaTime() - start
        if still { place(plan, root: root, scale: scale, live: false) }
        return true
    }

    private func place(_ plan: LoomMetalGlassGroup.Plan, root: CALayer, scale: CGFloat, live: Bool) {
        guard let host else { return }
        let frame: CGRect
        if live, let p = host.presentation(), let r = root.presentation() {
            frame = p.convert(plan.canvas, from: r)
        } else {
            frame = host.convert(plan.canvas, from: root)
        }
        if output.frame != frame { output.frame = frame }
        if output.contentsScale != scale { output.contentsScale = scale }
        if output.superlayer !== host || host.sublayers?.first !== output { host.insertSublayer(output, at: 0) }
    }
}

@available(macOS 10.14, *)
extension LoomMetalGlassPipelines {
    func renderControl(_ plan: LoomMetalGlassGroup.Plan, backdrop: MTLTexture, overlay: MTLTexture?, keepComposite: Bool,
                       content: @escaping (MTLCommandBuffer, MTLTexture) -> Bool, completion: ((Bool, Double) -> Void)? = nil) -> MTLTexture? {
        guard let cb = queue.makeCommandBuffer() else { return nil }
        let w = backdrop.width, h = backdrop.height
        guard let out = keepComposite ? device.makeTexture(descriptor: LoomMetalGlassPipelines.surfaceDescriptor(w, h)) : cached("control.composite", w, h, .bgra8Unorm),
              copy(cb, from: backdrop, to: out), content(cb, out) else { return nil }
        if let overlay, !diff(cb, composite: out, backdrop: backdrop, into: overlay) { return nil }
        if let completion {
            cb.addCompletedHandler { done in
                let ok = done.error == nil
                let seconds = done.loomGPUSeconds
                DispatchQueue.main.async { completion(ok, seconds) }
            }
            submit(cb)
            return out
        }
        finish(cb)
        return cb.error == nil ? out : nil
    }
}
