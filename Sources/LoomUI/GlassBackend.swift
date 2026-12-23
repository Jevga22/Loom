import Foundation
import Metal
import LoomCore
import LoomGeometry

public enum LoomGlassBackend: String, CaseIterable {
    case metal
    case gpui
}

public enum LoomGlassSetup {
    public static var isEnabled: Bool {
        get { LoomMetalGlass.enabled }
        set {
            guard newValue != LoomMetalGlass.enabled else { return }
            LoomMetalGlass.enabled = newValue
            LoomMetalGlass.contentsChanged()
        }
    }

    public static var backend: LoomGlassBackend {
        get { LoomGlassBackends.shared.requested }
        set {
            LoomGlassBackends.shared.requested = newValue
            LoomGlassBackends.shared.prepare()
        }
    }

    public static var activeBackend: LoomGlassBackend? { LoomMetalGlass.usable ? LoomGlassBackends.shared.active : nil }

    public static func use(_ backend: LoomGlassBackend, gpui bundle: Bundle? = nil) {
        if let bundle { LoomGlassBackends.shared.bundle = bundle }
        self.backend = backend
        isEnabled = true
    }
}

final class LoomGlassBackends {
    static let shared = LoomGlassBackends(environment: ProcessInfo.processInfo.environment)
    static let bundleName = "LoomGPUI.bundle"

    let isRequestedByEnvironment: Bool
    var requested: LoomGlassBackend { didSet { if requested != oldValue { changed() } } }
    var bundle: Bundle? { didSet { if bundle !== oldValue { changed() } } }
    private let environment: [String: String]
    private let find: (LoomGlassBackends) -> LoomGlassGPUI?
    private let warm: (LoomGlassGPUI) -> Void
    private var resolved: LoomGlassGPUI??

    init(environment: [String: String], find: @escaping (LoomGlassBackends) -> LoomGlassGPUI? = { $0.load() },
         warm: @escaping (LoomGlassGPUI) -> Void = { LoomGlassWarmUp.shared.start($0) }) {
        let named = environment["TG_LOOM_GLASS_BACKEND"].flatMap(LoomGlassBackend.init)
        self.environment = environment
        self.find = find
        self.warm = warm
        requested = named ?? .metal
        isRequestedByEnvironment = named != nil
    }

    var active: LoomGlassBackend { gpui == nil ? .metal : .gpui }

    var gpui: LoomGlassGPUI? {
        guard requested == .gpui else { return nil }
        if let resolved { return resolved }
        let made = find(self)
        if made == nil { NSLog("Loom glass: the GPUI renderer is not available, Metal draws the glass") }
        resolved = .some(made)
        if let made { warm(made) }
        return made
    }

    func prepare() {
        guard requested == .gpui else { return }
        DispatchQueue.main.async { _ = self.gpui }
    }

    private func changed() {
        resolved = nil
        LoomMetalGlass.contentsChanged()
    }

    private func load() -> LoomGlassGPUI? {
        let candidates = [bundle, namedBundle, Bundle.main.builtInPlugInsURL.flatMap { Bundle(url: $0.appendingPathComponent(Self.bundleName)) }]
        for case let candidate? in candidates {
            guard let type = candidate.principalClass as? ValueTransformer.Type else { continue }
            if let gpui = LoomGlassGPUI(type.init()) { return gpui }
        }
        return nil
    }

    private var namedBundle: Bundle? {
#if DEBUG || LOOM_BENCH
        guard let path = environment["LOOM_GPUI_BUNDLE"], path.hasPrefix("/") else { return nil }
        return Bundle(path: path)
#else
        return nil
#endif
    }
}

@available(macOS 10.14, *)
extension LoomMetalGlassPipelines {
    func drawsGPUI(_ plan: LoomMetalGlassGroup.Plan, over out: MTLTexture, commandBuffer: MTLCommandBuffer, build: (GlassProgramBuilder) -> Bool) -> Bool {
        guard let gpui = LoomGlassBackends.shared.gpui else { return false }
        let builder = GlassProgramBuilder(frame: GlassProgramFrame(originPixels: plan.originPixels, size: [out.width, out.height]))
        guard build(builder) else { return gpui.missed("the glass has no program") }
        if builder.steps.isEmpty { return true }
        guard let bytes = builder.finish()?.encoded() else { return gpui.missed("the program is not valid") }
        return gpui.encode(Data(bytes), over: out, commandBuffer: commandBuffer) || gpui.missed("the renderer refused the program")
    }

    func program(_ builder: GlassProgramBuilder, plan: LoomMetalGlassGroup.Plan, press: [GlassProgramPress], lensed: (MTLTexture, CGRect)?) -> Bool {
        let scale = plan.scene.scale
        var shape = GlassProgramShape.analytic
        if let path = plan.sdfPath {
            guard let outline = GlassProgramOutline(path, rect: plan.sdfRect, scale: scale) else { return false }
            shape = .path(outline, dark: plan.sdfDark)
        } else if !plan.sdfGroup.isEmpty {
            var members: [GlassProgramMember] = []
            for member in plan.sdfGroup {
                if let element = member.rounded {
                    members.append(.rounded(element, rect: GlassProgramOutline.list(member.rect)))
                } else if let outline = GlassProgramOutline(member.path, rect: member.rect, scale: scale) {
                    members.append(.path(outline))
                }
            }
            guard members.count == plan.sdfGroup.count else { return false }
            shape = .group(members, rect: GlassProgramOutline.list(plan.sdfRect), smoothness: plan.sdfSmoothness, clamp: plan.sdfClamp)
        }
        var content: GlassProgramContent?
        if let (texture, rect) = lensed {
            guard let pixels = pixels(texture) else { return false }
            content = GlassProgramContent(rgba: pixels, width: texture.width, height: texture.height, rect: GlassProgramOutline.list(rect))
        }
        return builder.glass(GlassProgramGlass(plan: plan.core, shape: shape, content: content, press: press))
    }

    func lensContent(_ plan: LoomMetalGlassGroup.Plan, rect: CGRect, canvas: [Double], scale: Double, progress: Double, dark: Bool) -> (MTLCommandBuffer, MTLTexture) -> Bool {
        let local = CGRect(x: rect.minX - plan.canvas.minX, y: rect.minY - plan.canvas.minY, width: rect.width, height: rect.height)
        let pillOffset = dark ? 0.08 : -0.08
        return { cb, out in
            if self.drawsGPUI(plan, over: out, commandBuffer: cb, build: {
                $0.lens(rect: rect, canvas: canvas, scale: scale, progress: progress, dark: dark, plan: plan.core)
            }) { return true }
            let saved = self.gcOrigin
            self.gcOrigin = [Float(plan.originPixels[0]), Float(plan.originPixels[1]), Float(scale)]
            defer { self.gcOrigin = saved }
            if progress < 1, !self.vibrant(cb, out, LoomGlassVibrant(matrix: LoomGlassVibrant.offset(pillOffset), opacity: 1 - progress,
                                                                     shape: (rect, Double(rect.height) / 2)),
                                           canvas: CGSize(width: canvas[0], height: canvas[1]), scale: scale, gamma: 2.2) { return false }
            guard progress > 0.001 else { return true }
            let z = MetalGlassPress.lensSourceSize(lens: local, scale: scale)
            return self.encode(plan, source: out, out: out, commandBuffer: cb, foregroundAspect: Double(z.width / z.height), layerOpacity: progress)
        }
    }

    private func pixels(_ texture: MTLTexture) -> [UInt8]? {
        guard let copy = device.makeTexture(descriptor: Self.surfaceDescriptor(texture.width, texture.height)), let cb = queue.makeCommandBuffer(),
              self.copy(cb, from: texture, to: copy) else { return nil }
        finish(cb)
        guard cb.error == nil, let data = LoomShaders.readBack(copy)?.dataProvider?.data as Data?, data.count >= texture.width * texture.height * 4 else { return nil }
        var bytes = Array(data.prefix(texture.width * texture.height * 4))
        for i in stride(from: 0, to: bytes.count, by: 4) { bytes.swapAt(i, i + 2) }
        return bytes
    }
}

extension LoomGlassWarmUp {
    func start(_ gpui: LoomGlassGPUI, completion: ((Bool) -> Void)? = nil) {
        start(target: gpui.warmUpTarget, completion: completion)
    }
}

final class LoomGlassGPUI {
    private let renderer: ValueTransformer
    private(set) var draws = 0
    private(set) var misses = 0
    private var reported = Set<String>()

    init?(_ renderer: ValueTransformer) {
        guard (renderer.transformedValue(["glass"]) as? NSNumber)?.boolValue == true else { return nil }
        self.renderer = renderer
    }

    func missed(_ reason: String) -> Bool {
        misses += 1
        if reported.insert(reason).inserted { NSLog("Loom glass: Metal draws a frame because %@", reason) }
        return false
    }

    fileprivate func warmUpTarget() -> LoomGlassWarmUp.Target? {
        guard #available(macOS 10.14, *), let device = MTLCreateSystemDefaultDevice() else { return nil }
        return (device.registryID, { side in
            let descriptor = LoomMetalGlassPipelines.surfaceDescriptor(side, side)
            descriptor.storageMode = .private
            guard let frame = device.makeTexture(descriptor: descriptor),
                  let commandBuffer = device.makeCommandQueue()?.makeCommandBuffer() else { return nil }
            return { program in
                let encoded = self.warm(program, over: frame, commandBuffer: commandBuffer)
                if !encoded { NSLog("Loom glass: the GPUI renderer could not be warmed up") }
                return encoded
            }
        })
    }

    func warm(_ program: Data, over texture: MTLTexture, commandBuffer: MTLCommandBuffer) -> Bool {
        (renderer.transformedValue(["glassWarm", commandBuffer, texture, program]) as? NSNumber)?.boolValue == true
    }

    func encode(_ program: Data, over texture: MTLTexture, commandBuffer: MTLCommandBuffer) -> Bool {
        guard (renderer.transformedValue(["glass", commandBuffer, texture, program]) as? NSNumber)?.boolValue == true else { return false }
        draws += 1
        return true
    }
}
