import Foundation
import LoomSIMD
import LoomCore
import LoomUI
import Loom3DPhysics
import LoomModelPayload
import LoomGame

public extension Loom3D {
    private static var installed = false

    static func install() {
        guard !installed else { return }
        installed = true
        LoomPlugins.register { view, document in
            LoomScenePlugin.applies(to: document) ? LoomScenePlugin(view: view) : nil
        }
        for f in LoomStandardLibrary.g3d.functions {
            let name = f.name
            switch f.kind {
            case .action:
                LoomStandardLibrary.pluginActions[name] = { args, call in
                    guard let view = call.origin as? LoomView, let p = view.plugin(LoomScenePlugin.self) else { return }
                    p.perform(name, args)
                }
            default:
                LoomStandardLibrary.scopedPluginQueries[name] = { args, origin in
                    (origin as? LoomView)?.plugin(LoomScenePlugin.self)?.query(name, args) ?? .null
                }
            }
        }
    }

    static var headless = false

    static var forceNoMetal: Bool {
        get { Metal3D.disabled }
        set { Metal3D.disabled = newValue }
    }
}

public struct LoomSceneStats {
    public var nodes = 0
    public var frames = 0
    public var draws = 0
    public var ticks = 0
    public var lastFrameMs: Double = 0
    public var maxFrameMs: Double = 0
    public var totalFrameMs: Double = 0
    public var gpuMs: Double = 0
    public var drawCalls = 0
    public var instances = 0
    public var triangles = 0
    public var culled = 0
    public var skipped = 0
    public var drawableBytes = 0
    public var drawableWaitMs: Double = 0
    public var panelTextureBytes = 0
    public var running = false
    public var paused = false
    public var metal = false
    public init() {}
}

public final class LoomScenePlugin: LoomViewPlugin {
    typealias Camera = SceneCamera3D

    public static func applies(to document: Document) -> Bool {
        document.uses(.scene3d)
    }

    weak var view: LoomView?
    let core = SceneRuntime3D()
    public var scene: Scene3DModel { core.scene }
    public internal(set) weak var container: Element?
    var config: SceneConfig3D { get { core.config } set { core.config = newValue } }
    var tiltShift: TiltShift3D?
    var configValue: Value { get { core.configValue } set { core.configValue = newValue } }
    var renderer: SceneRenderer?
    let hostStorage = ScenePluginHostStorage()
    var triedMetal = false
    var stopFrames: (() -> Void)?
    var handlers: Set<String> { get { core.handlers } set { core.handlers = newValue } }
    var animationEventParameters = 1
    private var handlesTick = false
    var ticking: Bool { handlesTick && config.ticks }
    var asciiAnimating = false
    var hoverPoint: CGPoint?
    var pendingTap: (point: CGPoint, travel: CGFloat)?
    var pressing = false
    static let tapSlop: CGFloat = 4
    var hoveredId = ""
    var slowFrames = 0
    var needsDraw = true
    var skippedFrames: UInt32 = 0
    static let sustainedSkips = 8
    var followSettled: Bool { game.followSettled }
    let gameKeys: LoomGameKeys
    var focused = false
    var uniforms = Uniforms3D()
    var planes: [F4] = Array(repeating: F4(0, 0, 0, 0), count: 6)
    var viewProj = M4(diagonal: F4(1, 1, 1, 1))
    var eye = F3(0, 0, 0)
    var lookTarget = F3(0, 0, -1)
    var size: CGSize { get { core.size } set { core.size = newValue } }
    var physics: ScenePhysics? { get { core.physics } set { core.physics = newValue } }
    var physicsAwake: Bool { get { core.physicsAwake } set { core.physicsAwake = newValue } }
    var game: Scene3DGame { core.game }
    private lazy var requestedModels = ModelRequests3D { [weak self] in
        guard let self else { return }
        for scene in [self] + self.extras where scene.scene.refreshPendingModels() {
            scene.needsDraw = true
            scene.schedule()
        }
    }
    public var physicsStats: ScenePhysicsStats? { physics?.stats }
    public internal(set) var stats = LoomSceneStats()
    public var onFrame: ((LoomSceneStats) -> Void)?
    static let slowFramesToPause = 30

    let usesPanels: Bool
    let index: Int
    let hostsSeveralScenes: Bool
    private(set) var extras: [LoomScenePlugin] = []
    private weak var group: LoomScenePlugin?
    private weak var pressedScene: LoomScenePlugin?
    public static let maxScenes = 4
    var placements: [ObjectIdentifier: PanelPlacement] = [:]
    var panelTextures: [ObjectIdentifier: PanelTexture] = [:]
    var panelRastersDeferred = false
    var panelsBehind = false
    public var needs: LoomPluginNeeds { usesPanels ? [.transforms, .hitMapping] : [] }
    public var transformOrder: Int { 200 }

    init(view: LoomView, index: Int = 0) {
        self.view = view
        self.index = index
        let doc = view.runtime.document
        usesPanels = index == 0 && doc.uses(.panel3d)
        hostsSeveralScenes = index == 0 && LoomSceneDocument.hostsSeveralScenes(doc)
        gameKeys = LoomGameKeys(doc, hearsKeyUp: false)
        handlers = Set(doc.handlers.map { $0.name })
        animationEventParameters = doc.handlers.first(where: { $0.name == "animationEvent" })?.parameters ?? 1
        handlesTick = index == 0 && handlers.contains("tick")
        game.fixedTicking = index == 0 && handlers.contains("fixedTick")
        scene.trust = view.trust
        scene.limits = SceneLimits.forTrust(view.trust)
        scene.allowsPhysics = view.trust == .app || view.models == nil
        scene.modelResolver = { [weak self] name, trust in
            self?.resolveModel(named: name, trust: trust)
        }
        if usesPanels {
            LoomPanelContents.watch()
            hostStorage.panelContentsObserver = NotificationCenter.default.addObserver(forName: LoomPanelContents.changed, object: nil, queue: .main) { [weak self] _ in
                self?.panelContentsChanged()
            }
        }
    }

    private func resolveModel(named name: String, trust: LoomTrust) -> Model3DAsset? {
        if let lead = group { return lead.resolveModel(named: name, trust: trust) }
        if let source = view?.models { return ModelLibrary.asset(named: name, from: source, trust: trust) }
        return requestedModels.asset(named: name, trust: trust)
    }

    public static func hostsSeveralScenes(_ document: Document) -> Bool { LoomSceneDocument.hostsSeveralScenes(document) }
    public static func pluginEngine190Feature(_ document: Document) -> String? { LoomSceneDocument.pluginEngine190Feature(document) }

    static let releaseHiddenAfter: Double = 3
    static var trimModelsAfter: Double = 10
    private(set) static var liveScenes = 0
    private static var trimModels: DispatchWorkItem?
    private var countsAsLive = false

    func enterLive() {
        guard !countsAsLive else { return }
        countsAsLive = true
        Self.liveScenes += 1
        Self.trimModels?.cancel()
        Self.trimModels = nil
    }

    private func leaveLive() {
        guard countsAsLive else { return }
        countsAsLive = false
        Self.liveScenes -= 1
        guard Self.liveScenes == 0 else { return }
        let work = DispatchWorkItem { if LoomScenePlugin.liveScenes == 0 { ModelLibrary.clearCache() } }
        Self.trimModels = work
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.trimModelsAfter, execute: work)
    }
    public func detach(_ view: LoomView) {
        for extra in extras { extra.detach(view) }
        extras = []
        leaveLive()
        stopObservingWindow()
        stop()
        physics?.removeAll()
        physics = nil
        removeLayers()
    }

    deinit {
        leaveLive()
        stopFrames?()
    }

    func findContainer(_ root: Element) -> Element? {
        if let c = container, c.style.scene3d != .null, SceneRuntime3D.isAttached(c, to: root) { return c }
        if root.kind == .scene3D, root.style.scene3d != .null { return root }
        var found: Element?
        root.forEachDescendant { e in if found == nil, e.kind == .scene3D, e.style.scene3d != .null { found = e } }
        return found
    }

    public func didRender(_ view: LoomView) {
        guard let root = view.runtime.root, let c = findContainer(root) else {
            container = nil
            stop()
            if !extras.isEmpty { syncExtras(view, root: view.runtime.root, primary: nil) }
            return
        }
        bind(c, view)
        if hostsSeveralScenes { syncExtras(view, root: root, primary: c) }
    }

    func syncExtras(_ view: LoomView, root: Element?, primary: Element?) {
        var found: [Element] = []
        root?.forEachDescendant { e in
            if found.count < Self.maxScenes - 1, e !== primary, e.kind == .scene3D, e.style.scene3d != .null { found.append(e) }
        }
        var spare = extras
        var next: [LoomScenePlugin] = []
        for c in found {
            if let i = spare.firstIndex(where: { $0.container === c }) {
                next.append(spare.remove(at: i))
            } else {
                let extra = LoomScenePlugin(view: view, index: 1)
                extra.group = self
                extra.windowChanged(view)
                next.append(extra)
            }
        }
        for gone in spare { gone.detach(view) }
        extras = next
        for (extra, c) in zip(next, found) { extra.bind(c, view) }
    }

    private var materialSource: Value?

    func bind(_ c: Element, _ view: LoomView) {
        scene.trust = view.trust
        let shaders = view.trust == .app ? nil : view.runtime.document.meta["shaders"]
        if shaders != materialSource {
            materialSource = shaders
            scene.portableMaterials = shaders == nil ? [:] : SceneDriver3D.materials(in: view.runtime.document)
        }
        scene.limits = SceneLimits.forTrust(view.trust)
        if container !== c {
            container = c
            scene.structureDirty = true
            needsDraw = true
        }
        if c.style.scene3d != configValue {
            let camera = config.camera
            applyConfig(c.style.scene3d)
            if config.camera != camera { noteInteraction() }
        }
        attachLayer(c)
        if scene.sync(c) { needsDraw = true }
        if scene.usesMaterialShaders { syncMaterialTextures(view) }
        asciiAnimating = config.effectiveAscii.map { $0.animate && ($0.animatesWithoutNodes || scene.hasAnimatedAsciiNodes) } ?? false
        if scene.hasTerrainWork {
            renderer?.metal.prepareTerrainPipeline()
        }
        if scene.hasPendingModels && scene.refreshPendingModels() { needsDraw = true }
        if usesPanels {
            markTouchedPanels(view)
            if panelTextures.values.contains(where: { $0.dirty }) { needsDraw = true }
        }
        syncPhysics()
        if c.frame.size != size {
            size = c.frame.size
            needsDraw = true
        }
        focusIfNeeded(view)
        if !scene.modelEvents.isEmpty { dispatchModelEvents(view) }
        schedule()
    }

    func syncMaterialTextures(_ view: LoomView) {
        scene.shaderLibrary = view.shaderLibraryKey
        scene.scale = Float(windowScale(view))
        scene.syncMaterialInputs(source: { $0.materialSource }) { value in
            LoomMaterialTextures(value, view: view, element: container, changed: { [weak self] in
                self?.needsDraw = true
                self?.schedule()
            })
        }
    }

    func applyConfig(_ v: Value) {
        tiltShift = TiltShift3D(v.asRecord?["tiltShift"])
        core.applyConfig(v, trust: view?.trust ?? .untrusted, ambientFps: Self.ambientFps) { applyTiming($0) }
        stats.paused = config.paused
        slowFrames = 0
        needsDraw = true
    }

    func applyTiming(_ ph: ScenePhysics) {
        core.configureTiming(ph, trust: view?.trust ?? .untrusted, fixedTicking: game.fixedTicking,
                             handle: { [weak self] name, args in _ = self?.view?.handle(name, args) },
                             onFreeze: { NSLog("Loom3D: %@", $0) },
                             beforeTick: { [weak self] in self?.needsDraw = false },
                             afterTick: { [weak self] in if let self, self.needsDraw { self.scene.update() } })
    }

    func asciiDetailRects() -> ([SIMD4<Float>], Int) {
        scene.asciiDetailRects(viewProj)
    }

    var wantsClock: Bool {
        guard slowFrames < Self.slowFramesToPause else { return false }
        return scene.hasTerrainWork || !config.paused && (scene.moving || scene.tweening || scene.animatingModels || ticking || game.fixedTicking || !followSettled || panelAnimating || physicsAwake || asciiAnimating || scene.swayingGrass || scene.hasWater || scene.swaying || scene.shimmering || scene.particlesActive || scene.emittersActive || scene.dust.alive(at: scene.time) || renderer?.resourcesPending == true || scene.picturesSlide)
    }

    static let ambientFps: Double = 60
    static let ambientAfter: Double = 1.5
    var lastInteraction: Double = 0
    private(set) var clockFps: Double = 0
    private var lastTickAt: Double = 0

    var wantsFullRate: Bool {
        let input = ScenePluginPolicy.isInputActive(now: mediaTime(), lastInteraction: lastInteraction, ambientAfter: Self.ambientAfter, pressing: pressing, hasKeysDown: gameKeys.hasTaken, gesture: view?.pointerGestureActive ?? false)
        return ScenePluginPolicy.wantsFullRate(input: input, pending: scene.hasTerrainWork || renderer?.resourcesPending == true, idleFps: config.idleFps,
                                               motion: !followSettled || physicsAwake || game.fixedTicking || ticking || panelAnimating || !(physics?.navAgents.isEmpty ?? true))
    }

    var targetFps: Double {
        ScenePluginPolicy.targetFps(fullRate: wantsFullRate, idleFps: config.idleFps, ambientFps: Self.ambientFps)
    }

    func noteInteraction() {
        lastInteraction = mediaTime()
        if clockFps != 0 { resubscribe() }
    }

    func resubscribe() {
        guard let view, let previous = stopFrames else { return }
        clockFps = targetFps
        stopFrames = view.loomFrames(maxFps: clockFps) { [weak self] dt in self?.tick(dt) }
        previous()
    }

    func syncPhysics() {
        guard let view else { scene.bodiesChanged = false; return }
        core.syncPhysics(trust: view.trust, fixedTicking: game.fixedTicking) { applyTiming($0) }
    }

    func schedule() {
        guard let view else { return }
        if wantsClock {
            if stopFrames == nil {
                stats.running = true
                clockFps = targetFps
                stopFrames = view.loomFrames(maxFps: clockFps) { [weak self] dt in self?.tick(dt) }
            }
        } else {
            stop()
            if needsDraw && slowFrames < Self.slowFramesToPause {
                render(dt: 0)
                if !followSettled && wantsClock { schedule() }
            } else if needsDraw && usesPanels {
                placePausedPanels()
            }
        }
    }

    func stop() {
        stopFrames?()
        stopFrames = nil
        stats.running = false
    }

    public func tick(_ dt: Double) {
        guard let view, slowFrames < Self.slowFramesToPause else { stop(); return }
        stats.drawableWaitMs = 0
        let t0 = DispatchTime.now().uptimeNanoseconds
        let now = mediaTime()
        let gap = dt <= 0 && lastTickAt > 0 ? now - lastTickAt : dt
        lastTickAt = now
        let step = min(max(gap, 0), 0.1)
        if scene.hasTerrainWork {
            guard core.stepTerrain(syncPhysics: syncPhysics) else { return }
            needsDraw = true
        }
        if config.paused {
            if needsDraw { render(dt: 0) }
            if !scene.hasTerrainWork { stop() }
            return
        }
        core.advanceScene(step, stepPhysics: physicsAwake || game.fixedTicking || !(physics?.navAgents.isEmpty ?? true))
        if ticking { runTick(step, view) }
        if !scene.modelEvents.isEmpty { dispatchModelEvents(view) }
        render(dt: step, updated: true)
        if physics != nil { physicsEvents(view) }
        let ms = max(0, Double(DispatchTime.now().uptimeNanoseconds - t0) / 1e6 - (renderer?.stats.drawableWaitMs ?? 0))
        stats.frames += 1
        stats.lastFrameMs = ms
        stats.maxFrameMs = max(stats.maxFrameMs, ms)
        stats.totalFrameMs += ms
        if ms > scene.limits.frameBudgetMs * LoomScenePlugin.unoptimizedSlowdown {
            slowFrames += 1
            if slowFrames >= LoomScenePlugin.slowFramesToPause {
                config.paused = true
                stats.paused = true
                stop()
                return
            }
        } else {
            slowFrames = 0
        }
        onFrame?(stats)
        if !wantsClock {
            stop()
        } else if targetFps != clockFps {
            resubscribe()
        }
    }

    private func dispatchModelEvents(_ view: LoomView) {
        let count = handlers.contains("animationEvent") ? animationEventParameters : nil
        scene.dispatchModelEvents(parameters: count) { _ = view.handle($0, $1) }
    }

    func physicsEvents(_ view: LoomView) {
        core.dispatchPhysicsEvents { _ = view.handle($0, $1) }
    }

    func runTick(_ dt: Double, _ view: LoomView) {
        guard let elapsed = core.nextTickElapsed() else { return }
        stats.ticks += 1
        needsDraw = false
        view.handleTick(elapsed)
        if needsDraw { scene.update() }
    }

    func updateCamera(dt: Double) {
        let frame = core.project(after: dt, drawing: true, shadowsEnabled: renderer != nil)
        viewProj = frame.viewProj
        eye = frame.eye
        lookTarget = frame.target
        for i in 0..<6 { planes[i] = frame.planes[i] }
        uniforms.viewProj = viewProj
        uniforms.camPos = F4(frame.eye, 1)
        var ripples = 0
        for id in scene.rippleIds {
            guard let n = scene.node(id), n.shown else { continue }
            let p = F4(n.worldPosition, 1)
            switch ripples {
            case 0: uniforms.ripples.0 = p
            case 1: uniforms.ripples.1 = p
            case 2: uniforms.ripples.2 = p
            default: uniforms.ripples.3 = p
            }
            ripples += 1
        }
        var pushers = SIMD16<Float>()
        for (k, p) in scene.grassPushers.enumerated() {
            guard let n = scene.node(p.id), n.shown else { continue }
            let w = n.worldPosition
            pushers[k * 4] = w.x; pushers[k * 4 + 1] = w.y; pushers[k * 4 + 2] = w.z; pushers[k * 4 + 3] = p.radius
        }
        uniforms.pushers = pushers
        phases.advance(scene, gust: config.gust, cloudSpeed: config.atmosphere.cloudSpeed)
        let windDir = phases.direction
        scene.gust = Float(phases.gust)
        var rings: Float = 0
        for n in scene.particleNodes where n.shown { rings = max(rings, n.particles?.rings ?? 0) }
        uniforms.wind = F4(windDir.x, windDir.z, Float(phases.wind), rings)
        uniforms.weather = F4(config.atmosphere.mist, config.frost, Float(phases.gust), config.wetness)
        uniforms.clouds = config.atmosphere.clouds
        uniforms.cloudDrift = F4(Float(phases.clouds.x), Float(phases.clouds.y), 0, 0)
        let gustWraps = (phases.gustTurns / Self.clockWrap).rounded(.down)
        uniforms.phases = F4(Float((scene.time / Self.clockWrap).rounded(.down)), Float(gustWraps), Float(phases.gustTurns - gustWraps * Self.clockWrap), Float(phases.sway))
        uniforms.camRight = F4(frame.right, 0)
        uniforms.camUp = F4(frame.up, 0)
        let lights = frame.lighting ?? SceneLighting3D([])
        if config.effectiveContactShadows { uniforms.occluders = lights.contacts.packed }
        uniforms.clock = F4(Float(scene.time.truncatingRemainder(dividingBy: Self.clockWrap)), config.effectiveVignette, Float(ripples), Float(lights.contacts.count))
        uniforms.lightDir = F4(lights.direction, frame.shadow != nil ? 1 : 0)
        uniforms.lightColor = F4(lights.color, 0)
        uniforms.ambient = F4(lights.ambient, Float(lights.points))
        uniforms.pointPos = lights.pointPos
        uniforms.pointColor = lights.pointColor
        uniforms.fogColor = F4(Scene3DModel.rgb(config.resolvedFogColor), 1)
        if let (near, far) = config.fog {
            uniforms.fog = F4(near, far, 1, Float(SceneShadows3D.mapSize))
        } else {
            uniforms.fog = F4(0, 0, 0, Float(SceneShadows3D.mapSize))
        }
        if let fit = frame.shadow {
            uniforms.lightViewProj = fit.matrix
            uniforms.shadow = F4(fit.texel, fit.bias, config.shadows.strength, config.shadows.ambient)
        } else {
            uniforms.shadow = F4(0, 0, config.shadows.strength, 1)
        }
    }

    static let clockWrap = ScenePhases3D.clockWrap
    var phases = ScenePhases3D()

    func placePausedPanels() {
        guard container != nil, size.width >= 1, size.height >= 1 else { return }
        needsDraw = false
        scene.update()
        updateCamera(dt: 0)
        placePanels()
    }

    #if DEBUG
    static let unoptimizedSlowdown: Double = 16
    #else
    static let unoptimizedSlowdown: Double = 1
    #endif

    public func waitForGPU() { renderer?.waitIdle(); stats.gpuMs = renderer?.lastGPUMs ?? 0 }

    func ray(_ q: CGPoint) -> (F3, F3)? {
        SceneCamera3D.ray(through: q, in: size, viewProj: viewProj).map { ($0.origin, $0.direction) }
    }

    func coveredByInteractiveElement(_ view: LoomView, at p: CGPoint) -> Bool {
        guard let c = container, let top = view.interactiveElement(at: p), top !== c else { return false }
        var inside: Element? = top
        while let e = inside, e !== c {
            if e.style.panel3d != .null, case let .record(node) = e.style.node3d, node["hoverable"]?.isTruthy == false { return false }
            inside = e.parent
        }
        var ancestor: Element? = c.parent
        while let a = ancestor {
            if a === top { return false }
            ancestor = a.parent
        }
        return true
    }

    func sceneOwning(_ p: CGPoint, _ view: LoomView) -> LoomScenePlugin? {
        if let top = extras.last(where: { $0.local(p, view) != nil }) { return top }
        return local(p, view) != nil ? self : nil
    }

    func owns(_ p: CGPoint, _ view: LoomView) -> Bool {
        let lead = group ?? self
        guard !lead.extras.isEmpty else { return true }
        return lead.sceneOwning(p, view) === self
    }

    func sceneHolding(_ name: String, _ args: [Value]) -> LoomScenePlugin {
        guard !extras.isEmpty else { return self }
        return SceneRuntime3D.selectTarget(for: name, args, in: [self] + extras, scene: \.scene) ?? self
    }

    public func mouseDown(_ view: LoomView, at p: CGPoint, event: LoomInputEvent) -> Bool {
        guard !extras.isEmpty else { return press(view, at: p, event: event) }
        let target = sceneOwning(p, view) ?? self
        pressedScene = target
        return target.press(view, at: p, event: event)
    }

    func press(_ view: LoomView, at p: CGPoint, event: LoomInputEvent) -> Bool {
        noteInteraction()
        pendingTap = nil
        if usesPanels, panelTarget(view, at: p) != nil { return false }
        guard let q = local(p, view) else { return false }
        if coveredByInteractiveElement(view, at: p) { return false }
        pressing = true
        if handlers.contains("key") { focusOnPress(view) }
        guard let (o, d) = ray(q) else { return false }
        if !config.paused, let ph = physics, ph.beginGrab(origin: o, direction: d) {
            physicsAwake = true
            schedule()
            return true
        }
        guard handlers.contains("tap3d"), event.eventKind == .primaryDown, !event.eventModifiers.contains(.control) else { return false }
        pendingTap = (p, 0)
        view.beginDragGesture(at: p)
        return true
    }

    func tap(_ view: LoomView, at p: CGPoint) {
        guard let q = local(p, view), let args = core.tapArguments(at: q, viewProj: viewProj) else { return }
        _ = view.handle("tap3d", args)
        schedule()
    }

    public func mouseMoved(_ view: LoomView, at point: CGPoint?) {
        guard !extras.isEmpty else { return move(view, at: point, owner: true) }
        let owner = point.flatMap { sceneOwning($0, view) }
        for scene in [self] + extras where scene !== owner { scene.move(view, at: point, owner: false) }
        owner?.move(view, at: point, owner: true)
    }

    func move(_ view: LoomView, at point: CGPoint?, owner: Bool) {
        if owner { noteInteraction() }
        guard handlers.contains("hover3d") else { return }
        hoverPoint = point
        updateHover(view)
    }

    func hoverTarget(_ view: LoomView) -> (id: String, point: F3) {
        guard let p = hoverPoint, let q = local(p, view), owns(p, view) else { return ("", .zero) }
        if usesPanels, panelTarget(view, at: p) != nil { return ("", .zero) }
        if coveredByInteractiveElement(view, at: p) { return ("", .zero) }
        return core.hoverHit(at: q, viewProj: viewProj)
    }

    func updateHover(_ view: LoomView, deferred: Bool = false) {
        if config.hoverPaused || pressing || view.pointerGestureActive { return }
        let target = hoverTarget(view)
        guard target.id != hoveredId else { return }
        hoveredId = target.id
        let args = SceneRuntime3D.eventArguments(target.id, target.point)
        if deferred {
            DispatchQueue.main.async { [weak view] in _ = view?.handle("hover3d", args) }
        } else {
            _ = view.handle("hover3d", args)
        }
    }

    public func mouseDragged(_ view: LoomView, at point: CGPoint) -> Bool {
        (pressedScene ?? self).drag(view, at: point)
    }

    func drag(_ view: LoomView, at point: CGPoint) -> Bool {
        noteInteraction()
        if let press = pendingTap {
            let travel = max(press.travel, hypot(point.x - press.point.x, point.y - press.point.y))
            pendingTap = travel > Self.tapSlop ? nil : (press.point, travel)
        }
        guard let ph = physics, ph.grabbed != nil else { return false }
        if let q = local(point, view), let (origin, direction) = ray(q) { ph.moveGrab(origin: origin, direction: direction) }
        return true
    }

    public func mouseUp(_ view: LoomView, at point: CGPoint) -> Bool {
        let target = pressedScene ?? self
        pressedScene = nil
        return target.release(view, at: point)
    }

    func release(_ view: LoomView, at point: CGPoint) -> Bool {
        noteInteraction()
        if pressing {
            pressing = false
            if hoverPoint != nil, handlers.contains("hover3d") {
                DispatchQueue.main.async { [weak self, weak view] in
                    guard let self, let view else { return }
                    self.updateHover(view)
                }
            }
        }
        if let press = pendingTap {
            pendingTap = nil
            if hypot(point.x - press.point.x, point.y - press.point.y) <= Self.tapSlop { tap(view, at: press.point) }
        }
        guard let ph = physics, ph.grabbed != nil else { return false }
        ph.endGrab()
        schedule()
        return true
    }

    static func keyName(_ event: LoomInputEvent) -> String {
        LoomPlugins.keyName(event)
    }

    public func keyDown(_ view: LoomView, event: LoomInputEvent) -> Bool {
        noteInteraction()
        guard let c = container, let root = view.runtime.root, SceneRuntime3D.isAttached(c, to: root) else { return false }
        let taken = gameKeys.press(String(event.keyCode), name: LoomScenePlugin.keyName(event), isRepeat: event.isARepeat) {
            view.handleTaking("key", $0, directInput: view.routesShortcutKeys)
        }
        if taken, !event.isARepeat { schedule() }
        return taken
    }

    public func keyUp(_ view: LoomView, event: LoomInputEvent) -> Bool {
        guard let released = gameKeys.release(String(event.keyCode)) else { return false }
        for event in released.events { _ = view.handle(event.name, event.arguments) }
        schedule()
        return true
    }

    func query(_ name: String, _ args: [Value]) -> Value {
        sceneHolding(name, args).answer(name, args)
    }

    func answer(_ name: String, _ args: [Value]) -> Value {
        core.answer(name, args, trust: view?.trust ?? .untrusted, keys: { self.gameKeys.list }) {
            scene.worldQuery($0, $1, size: size, viewProj: viewProj)
        }
    }

    public func perform(_ name: String, _ args: [Value]) {
        sceneHolding(name, args).act(name, args)
    }

    func act(_ name: String, _ args: [Value]) {
        let result = core.perform(name, args)
        guard result.handled else { return }
        if result.redraw { needsDraw = true }
        schedule()
    }
}
