import LoomBridge
import Foundation
import LoomCore
import LoomUI

public enum Loom2D {
    private static var installed = false

    public static func install() {
        guard !installed else { return }
        installed = true
        LoomPlugins.register { view, document in
            document.uses(.physics, .game) ? LoomPhysicsPlugin(view: view) : nil
        }
    }
}

public final class LoomPhysicsPlugin: LoomPage2D {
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

    public func tick(_ dt: Double) {
        guard let view, view.presentsPageScenes else { return }
        if view.effectBudget != nil, !view.updatePhysicsBudget(frame: true) { return }
        view.advancePageScene(by: dt)
    }

    public func perform(_ name: String, _ args: [Value]) {
        guard let view, view.effectBudget == nil || view.updatePhysicsBudget() else { return }
        _ = view.sceneCall(name, args, true)
    }

    public func query(_ name: String, _ args: [Value]) -> Value {
        view?.sceneCall(name, args, false) ?? .null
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
