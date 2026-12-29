import CLoomBridge
import LoomBridge
import Foundation
import LoomCore
import LoomSIMD
import LoomUI

extension Loom2D {
    private static var installed = false

    public static func install() {
        guard !installed else { return }
        installed = true
        LoomPlugins.register { view, document in
            LoomPhysicsPlugin.applies(to: document) ? LoomPhysicsPlugin(view: view) : nil
        }
        registerFunctions()
    }
}

extension LoomView: LoomPhysicsHost {
    public var physicsSimulation: LoomPhysicsSimulation? { nil }

    public func physicsPoint(_ point: CGPoint, in container: Element) -> CGPoint? {
        (container.renderObject as? LoomPluginLayer)?.convert(point, from: contentLayer)
    }

    public var pixelsPerPoint: CGFloat { window?.backingScaleFactor ?? 2 }
    public var isPhysicsFocused: Bool { LoomPhysicsPlugin.focused(self) }
    public var hasPhysicsWindow: Bool { window != nil }


    public func handlePhysics(_ name: String, _ arguments: [Value]) { _ = handle(name, arguments) }
}

extension LoomRopeShape: P2RopeDrawing {}
extension LoomPhysicsSimulation.JointRecord {
    var rope: LoomRopeShape? { drawing as? LoomRopeShape }
}

public final class LoomPhysicsPlugin: LoomPhysicsSimulation, LoomPage2D {
    package var usesPageScene: Bool { view?.presentsPageScenes == true }
    package let pagePhysicsEvents: [Value]
    weak var view: LoomView?
    private var focusObservers: [NSObjectProtocol] = []
    @_spi(Benchmark) public var isFocused: (LoomView) -> Bool = LoomPhysicsPlugin.focused
    package var gameFocused: Bool { view.map(isFocused) ?? false }

    init(view: LoomView) {
        self.view = view
        let doc = view.runtime.document
        pagePhysicsEvents = doc.handlers.map(\.name).filter { $0.hasPrefix("physics") || ["collide", "sensor", "arrive", "settle", "land", "jump"].contains($0) }.map(Value.string)
        super.init(host: view, document: doc, pointerTime: LoomTraceClock.uptime)
        pageCall = { [weak view] name, args, action in
            guard let view else { return .null }
            if action, view.effectBudget != nil, !view.updatePhysicsBudget() { return .null }
            return view.sceneCall(name, args, action) ?? .null
        }
        for name in LoomApplicationFocus.gained + LoomApplicationFocus.lost {
            focusObservers.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak view] _ in
                guard let view, view.effectBudget?.continuous != nil else { return }
                view.updatePhysicsBudget()
                view.updateNow()
            })
        }
    }

    deinit {
        focusObservers.forEach { NotificationCenter.default.removeObserver($0) }
    }

    public func didRender(_ view: LoomView) {}

    public func windowChanged(_ view: LoomView) {
        if view.effectBudget != nil { view.updatePhysicsBudget() }
    }

    public func detach(_ view: LoomView) {
        focusObservers.forEach { NotificationCenter.default.removeObserver($0) }
        focusObservers.removeAll()
    }

    public override func tick(_ dt: Double) {
        guard let view, view.presentsPageScenes else { return }
        if view.effectBudget != nil, !view.updatePhysicsBudget(frame: true) { return }
        view.advancePageScene(by: dt)
    }

    var usage: LoomPhysicsUsage {
        view?.runtime.handle?.use(loom_page_physics_usage) ?? .init()
    }

    public internal(set) override var stats: LoomPhysicsStats {
        get {
            let used = usage
            let run = view?.runtime.handle?.use { loom_page_physics_run($0, used.continuous) } ?? .init()
            var value = LoomPhysicsStats()
            value.bodies = used.bodies
            value.movingBodies = used.moving
            value.refusedBodies = used.refused
            value.awake = used.awake
            value.worlds = used.worlds
            value.joints = used.joints
            value.frames = run.frames
            value.steps = used.steps
            value.particles = used.particles
            value.continuous = used.continuous
            value.paused = used.paused
            value.running = used.running
            value.runs = run.runs
            value.refusedRuns = run.refused
            value.runSeconds = run.seconds
            value.frozen = Int(run.pause) >= LoomPhysicsIdle
            value.cpuMillisecondsLastSecond = run.cpu
            switch Int(run.pause) {
            case LoomPhysicsFocus: value.pause = "focus"
            case LoomPhysicsIdle: value.pause = "idle"
            case LoomPhysicsCPU: value.pause = "cpu"
            default: break
            }
            return value
        }
        set { super.stats = newValue }
    }

    private func pagePose(_ element: Element, in view: LoomView) -> LoomPluginTransform? {
        var paths: [ObjectIdentifier: [Value]] = [:]
        guard let way = view.runtime.pagePath(to: element, &paths),
              var r = view.runtime.handle?.observe([.string("bodyPose"), .list(way)]),
              let x = r.double(), let y = r.double(), let cosine = r.double(), let sine = r.double() else { return nil }
        return Self.transform(x, y, cosine, sine)
    }

    public func transform(for element: Element) -> LoomPluginTransform? {
        view.flatMap { pagePose(element, in: $0) }
    }

    public func hitTransform(for element: Element) -> LoomPluginTransform? { transform(for: element) }

    public func contentTransform(for element: Element) -> CGAffineTransform? {
        guard let view else { return nil }
        var paths: [ObjectIdentifier: [Value]] = [:]
        guard let way = view.runtime.pagePath(to: element, &paths),
              var r = view.runtime.handle?.observe([.string("bodyCamera"), .list(way)]),
              let x = r.double(), let y = r.double(), let zoom = r.double(), zoom > 0 else { return nil }
        return CGAffineTransform(translationX: -x / zoom, y: -y / zoom).scaledBy(x: 1 / zoom, y: 1 / zoom)
    }

    private static func transform(_ x: CGFloat, _ y: CGFloat, _ cosine: CGFloat, _ sine: CGFloat) -> LoomPluginTransform {
        var t = LoomPluginLayerPose.identity
        t.m11 = cosine
        t.m12 = sine
        t.m21 = -sine
        t.m22 = cosine
        t.m41 = x
        t.m42 = y
        return t
    }

    static func focused(_ view: LoomView) -> Bool {
        guard LoomApplicationFocus.isActive, let window = view.window else { return false }
        return window.isKeyWindow
    }

    public func mouseDown(_ view: LoomView, at p: CGPoint, event: LoomInputEvent) -> Bool { view.scenePointer(4, p) != nil }
    public func mouseDragged(_ view: LoomView, at p: CGPoint) -> Bool { view.scenePointer(5, p) != nil }
    public func mouseUp(_ view: LoomView, at p: CGPoint) -> Bool { view.scenePointer(6, p) != nil }

    static func keyName(_ event: LoomInputEvent) -> String { LoomPlugins.keyName(event) }

    public func keyDown(_ view: LoomView, event: LoomInputEvent) -> Bool {
        guard var stats = view.runtime.handle?.observe([.string("physicsStats")]), let worlds = stats.count(), worlds > 0 else { return false }
        return view.sceneKey("p2d.keys", event, down: true)
    }

    public func keyUp(_ view: LoomView, event: LoomInputEvent) -> Bool { view.sceneKey("p2d.keys", event, down: false) }
}
