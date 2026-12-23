import Foundation
import LoomGeometry
import Metal
import LoomCore

extension LoomShaderPass {
    static func list(_ value: Value, trusted: Bool, theme: LoomTheme, space: CGColorSpace) -> [LoomShaderPass]? {
        list(value, trusted: trusted) { LoomShaderState.pack($0, theme: theme, space: space) }
    }

    init?(_ value: Value, trusted: Bool, theme: LoomTheme, space: CGColorSpace) {
        self.init(value, trusted: trusted) { LoomShaderState.pack($0, theme: theme, space: space) }
    }
}

final class LoomPassTexturePool {
    static let shared = LoomPassTexturePool()
    static let byteLimit = 64 << 20
    static let idleLimit = 16 << 20
    private let lock = NSLock()
    private var idle: [MTLTexture] = []
    private(set) var bytes = 0
    private var idleBytes = 0
    private(set) var created = 0

    static func cost(_ t: MTLTexture) -> Int { t.width * t.height * 4 }

    var idleCount: Int {
        lock.lock()
        defer { lock.unlock() }
        return idle.count
    }

    func acquire(width: Int, height: Int, device: MTLDevice) -> MTLTexture? {
        guard width > 0, height > 0, width <= 8192, height <= 8192 else { return nil }
        lock.lock()
        defer { lock.unlock() }
        if let i = idle.firstIndex(where: { $0.width == width && $0.height == height }) {
            let t = idle.remove(at: i)
            idleBytes -= Self.cost(t)
            return t
        }
        let cost = width * height * 4
        while bytes + cost > Self.byteLimit, !idle.isEmpty {
            let t = idle.removeFirst()
            bytes -= Self.cost(t)
            idleBytes -= Self.cost(t)
        }
        guard bytes + cost <= Self.byteLimit else { return nil }
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: width, height: height, mipmapped: false)
        d.usage = [.renderTarget, .shaderRead]
        d.storageMode = .private
        guard let t = device.makeTexture(descriptor: d) else { return nil }
        bytes += cost
        created += 1
        return t
    }

    func release(_ textures: [MTLTexture]) {
        guard !textures.isEmpty else { return }
        lock.lock()
        defer { lock.unlock() }
        for t in textures {
            idle.append(t)
            idleBytes += Self.cost(t)
        }
        while idleBytes > Self.idleLimit, !idle.isEmpty {
            let t = idle.removeFirst()
            bytes -= Self.cost(t)
            idleBytes -= Self.cost(t)
        }
    }

    func drain() {
        lock.lock()
        defer { lock.unlock() }
        for t in idle { bytes -= Self.cost(t) }
        idle.removeAll()
        idleBytes = 0
    }
}

final class LoomPassSource {
    private let pool: LoomPassTexturePool
    private var key: Int?
    private(set) var texture: MTLTexture?
    private(set) var draws = 0
    private(set) var reuses = 0

    init(pool: LoomPassTexturePool = .shared) {
        self.pool = pool
    }

    deinit {
        if let texture { pool.release([texture]) }
    }

    func target(width: Int, height: Int, key: Int, device: MTLDevice) -> (texture: MTLTexture, fresh: Bool)? {
        if self.key == key, let texture, texture.width == width, texture.height == height {
            reuses += 1
            return (texture, false)
        }
        if let texture, texture.width != width || texture.height != height {
            pool.release([texture])
            self.texture = nil
        }
        guard let made = texture ?? pool.acquire(width: width, height: height, device: device) else { return nil }
        texture = made
        self.key = nil
        return (made, true)
    }

    func drawn(_ key: Int) {
        self.key = key
        draws += 1
    }
}

enum LoomShaderChain {
    struct Step {
        let pipeline: MTLRenderPipelineState?
        let pass: LoomShaderPass
    }

    struct Builtins {
        let blur: MTLRenderPipelineState
        let copy: MTLRenderPipelineState
    }

    static let maxSigma: Float = 40

    static func resolve(_ passes: [LoomShaderPass], library: Int?) -> [Step]? {
        let shaders = LoomShaders.shared
        var steps: [Step] = []
        steps.reserveCapacity(passes.count)
        for pass in passes {
            if let name = pass.name {
                guard let p = shaders.pipeline(name, library: library), !shaders.tripped.contains("\(library ?? 0):\(name)") else { return nil }
                steps.append(Step(pipeline: p, pass: pass))
            } else {
                steps.append(Step(pipeline: nil, pass: pass))
            }
        }
        return steps
    }

    private final class Frame {
        let device: MTLDevice
        let pool: LoomPassTexturePool
        var leased: [MTLTexture] = []
        var spare: [MTLTexture] = []

        init(device: MTLDevice, pool: LoomPassTexturePool) {
            self.device = device
            self.pool = pool
        }

        func take(_ w: Int, _ h: Int) -> MTLTexture? {
            if let i = spare.firstIndex(where: { $0.width == w && $0.height == h }) { return spare.remove(at: i) }
            guard let t = pool.acquire(width: w, height: h, device: device) else { return nil }
            leased.append(t)
            return t
        }

        func give(_ t: MTLTexture) {
            if leased.contains(where: { $0 === t }) { spare.append(t) }
        }
    }

    static func uniforms(size: CGSize, scale: CGFloat, time: Float, args: [Float], contentScale: CGFloat, sourceScale: CGFloat, target: MTLTexture) -> [Float] {
        [Float(size.width), Float(size.height), time, Float(scale)] + args + [Float(contentScale), Float(sourceScale), Float(target.width), Float(target.height)]
    }

    static func draw(_ buffer: MTLCommandBuffer, _ pipeline: MTLRenderPipelineState, into target: MTLTexture, uniforms: [Float], content: MTLTexture?, source: MTLTexture?, inputs: [LoomShaderTexture?], blur: [Float]? = nil) -> Bool {
        let shaders = LoomShaders.shared
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = target
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = buffer.makeRenderCommandEncoder(descriptor: pass) else { return false }
        var values = uniforms
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentBytes(&values, length: values.count * MemoryLayout<Float>.size, index: 0)
        if var blur {
            encoder.setFragmentBytes(&blur, length: blur.count * MemoryLayout<Float>.size, index: 1)
        }
        encoder.setFragmentTexture(content ?? shaders.placeholder, index: 0)
        for index in 0..<2 {
            let input = index < inputs.count ? inputs[index] : nil
            encoder.setFragmentTexture(input?.texture ?? shaders.placeholder, index: 1 + index)
            encoder.setFragmentSamplerState(input?.sampler ?? shaders.defaultSampler, index: index)
        }
        encoder.setFragmentTexture(source ?? shaders.placeholder, index: 3)
        encoder.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
        encoder.endEncoding()
        return true
    }

    static func blurUniform(direction: (Float, Float), sigma: Float, extendsEdges: Bool = false, within: SIMD4<Float>? = nil, linearLight: Bool = false) -> [Float] {
        let taps = LoomShaderPass.blurTaps(sigma: sigma)
        var out = [Float](repeating: 0, count: 4 + 128 + 8)
        out[0] = direction.0
        out[1] = direction.1
        out[2] = Float(taps.count / 2)
        out[3] = extendsEdges ? 1 : 0
        for (i, v) in taps.prefix(128).enumerated() { out[4 + i] = v }
        if let within {
            out[132] = within.x
            out[133] = within.y
            out[134] = within.z
            out[135] = within.w
        }
        out[136] = linearLight ? 1 : 0
        return out
    }

    static func normalizedWithin(_ rect: SIMD4<Float>?, size: CGSize) -> SIMD4<Float>? {
        guard let rect, size.width > 0, size.height > 0 else { return nil }
        let w = Float(size.width), h = Float(size.height)
        let minX = max(0, min(1, rect.x / w)), minY = max(0, min(1, rect.y / h))
        let maxX = max(minX, min(1, (rect.x + rect.z) / w)), maxY = max(minY, min(1, (rect.y + rect.w) / h))
        guard maxX > minX, maxY > minY else { return nil }
        return SIMD4(minX, minY, maxX, maxY)
    }

    static func encode(queue: MTLCommandQueue, pipeline: MTLRenderPipelineState, builtins: Builtins, target: MTLTexture, size: CGSize, scale: CGFloat, time: Float, args: [Float], texture: MTLTexture?, inputs: [LoomShaderTexture?], steps: [Step], pool: LoomPassTexturePool = .shared) -> MTLCommandBuffer? {
        encode(queue: queue, builtins: builtins, target: target, size: size, scale: scale, time: time, source: texture, inputs: inputs, steps: steps, pool: pool) { buffer, output in
            draw(buffer, pipeline, into: output, uniforms: uniforms(size: size, scale: scale, time: time, args: args, contentScale: scale, sourceScale: scale, target: output), content: texture, source: texture, inputs: inputs)
        }
    }

    static func encode(queue: MTLCommandQueue, builtins: Builtins?, target: MTLTexture, size: CGSize = .zero, scale: CGFloat = 1, time: Float = 0, source: MTLTexture? = nil, inputs: [LoomShaderTexture?], steps: [Step], pool: LoomPassTexturePool = .shared, cachedSource: (cache: LoomPassSource, key: Int)? = nil, first: (MTLCommandBuffer, MTLTexture) -> Bool) -> MTLCommandBuffer? {
        guard let device = LoomShaders.shared.device, let buffer = queue.makeCommandBuffer() else { return nil }
        let frame = Frame(device: device, pool: pool)
        let pw = target.width, ph = target.height
        let noArgs = [Float](repeating: 0, count: 32)
        var ok = true
        func fail() -> MTLCommandBuffer? {
            pool.release(frame.leased)
            return nil
        }
        let directToTarget = steps.isEmpty
        var current: MTLTexture
        if !directToTarget, builtins != nil, let cachedSource {
            guard let held = cachedSource.cache.target(width: pw, height: ph, key: cachedSource.key, device: device) else { return fail() }
            current = held.texture
            if held.fresh {
                ok = first(buffer, current)
                guard ok else { return fail() }
                cachedSource.cache.drawn(cachedSource.key)
            }
        } else {
            guard directToTarget || builtins != nil, let made = directToTarget ? target : frame.take(pw, ph) else { return fail() }
            current = made
            ok = first(buffer, current)
            guard ok else { return fail() }
        }
        guard let builtins else {
            if inputs.contains(where: { $0 != nil }) { buffer.addCompletedHandler { _ in withExtendedLifetime(inputs) {} } }
            return buffer
        }
        var stepIndex = 0
        while ok, stepIndex < steps.count {
            let step = steps[stepIndex]
            let last = stepIndex == steps.count - 1
            stepIndex += 1
            let sx = CGFloat(step.pass.scale), sy = CGFloat(step.pass.scaleY)
            if let pipeline = step.pipeline {
                let w = max(1, Int((CGFloat(pw) * sx).rounded())), h = max(1, Int((CGFloat(ph) * sy).rounded()))
                let output = last && w == pw && h == ph ? target : frame.take(w, h)
                guard let output else { return fail() }
                let contentScale = scale * CGFloat(current.width) / CGFloat(pw)
                ok = draw(buffer, pipeline, into: output, uniforms: uniforms(size: size, scale: scale * CGFloat(w) / CGFloat(pw), time: time, args: step.pass.args, contentScale: contentScale, sourceScale: scale, target: output), content: current, source: source, inputs: inputs)
                frame.give(current)
                current = output
                continue
            }
            let sigmaPoints = (step.pass.radius, step.pass.radiusY)
            guard max(sigmaPoints.0, sigmaPoints.1) * Float(scale) > 0.01 else { continue }
            let edge = step.pass.extendsEdges
            while max(sigmaPoints.0 * Float(current.width) / Float(pw), sigmaPoints.1 * Float(current.height) / Float(ph)) * Float(scale) > maxSigma, current.width > 2, current.height > 2 {
                guard let half = frame.take(max(1, current.width / 2), max(1, current.height / 2)) else { return fail() }
                ok = draw(buffer, builtins.copy, into: half, uniforms: uniforms(size: size, scale: scale, time: time, args: noArgs, contentScale: scale, sourceScale: scale, target: half), content: current, source: nil, inputs: [])
                frame.give(current)
                current = half
            }
            let outW = max(1, min(current.width, Int((CGFloat(pw) * sx).rounded())))
            let outH = max(1, min(current.height, Int((CGFloat(ph) * sy).rounded())))
            guard let horizontal = frame.take(outW, current.height) else { return fail() }
            let sigmaX = sigmaPoints.0 * Float(scale) * Float(current.width) / Float(pw)
            ok = ok && draw(buffer, builtins.blur, into: horizontal, uniforms: uniforms(size: size, scale: scale, time: time, args: noArgs, contentScale: scale, sourceScale: scale, target: horizontal), content: current, source: nil, inputs: [], blur: blurUniform(direction: (1, 0), sigma: sigmaX, extendsEdges: edge, within: normalizedWithin(step.pass.within, size: size), linearLight: step.pass.linearLight))
            frame.give(current)
            let toTarget = last && outW == pw && outH == ph
            guard let vertical = toTarget ? target : frame.take(outW, outH) else { return fail() }
            let sigmaY = sigmaPoints.1 * Float(scale) * Float(horizontal.height) / Float(ph)
            ok = ok && draw(buffer, builtins.blur, into: vertical, uniforms: uniforms(size: size, scale: scale, time: time, args: noArgs, contentScale: scale, sourceScale: scale, target: vertical), content: horizontal, source: nil, inputs: [], blur: blurUniform(direction: (0, 1), sigma: sigmaY, extendsEdges: edge, linearLight: step.pass.linearLight))
            frame.give(horizontal)
            current = vertical
        }
        guard ok else { return fail() }
        if current !== target {
            ok = draw(buffer, builtins.copy, into: target, uniforms: uniforms(size: size, scale: scale, time: time, args: noArgs, contentScale: scale, sourceScale: scale, target: target), content: current, source: nil, inputs: [])
            guard ok else { return fail() }
        }
        let leased = frame.leased
        let retained = inputs
        buffer.addCompletedHandler { _ in
            withExtendedLifetime(retained) {}
            pool.release(leased)
        }
        return buffer
    }
}
