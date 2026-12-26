import XCTest
import AppKit
import simd
@testable import Loom3D
@testable import LoomUI
import LoomCompiler
import LoomCore

final class SceneVisibilityAndPanelTests: XCTestCase {
    override func setUp() {
        Loom3D.install()
    }

    func view(_ source: String, trust: LoomTrust = .app, size: CGSize = CGSize(width: 400, height: 300)) throws -> LoomView {
        let doc = try LoomCompiler.compile(source)
        let v = LoomView(document: doc, frame: NSRect(origin: .zero, size: size), trust: trust)
        v.startSources()
        v.updateNow()
        return v
    }

    private func shown(_ source: String) throws -> (view: LoomView, window: NSWindow, plugin: LoomScenePlugin) {
        let view = LoomView(document: try LoomCompiler.compile(source), frame: NSRect(x: 0, y: 0, width: 400, height: 300), trust: .app)
        let window = NSWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        addTeardownBlock { window.close() }
        view.startSources()
        view.updateNow()
        let plugin = try XCTUnwrap(view.plugin(LoomScenePlugin.self))
        plugin.render(dt: 0)
        return (view, window, plugin)
    }

    func panelNode(_ p: LoomScenePlugin, _ text: String) -> Node3D? {
        p.scene.panels.first { n in
            var found = false
            n.element?.forEachDescendant { if $0.kind == .text, $0.style.text == text { found = true } }
            return found
        }
    }

    func testClicksOnOverlaysAboveASceneReachTheOverlay() throws {
        let (view, window, p) = try shown("""
        state taps = 0
        state presses = 0
        state hudTaps = 0
        on tap3d(id, x, y, z) { taps += 1 }
        ZStack(alignment: .topLeading) {
            Scene3D(camera: .perspective(fov: 40, position: [0, 6, 8], target: [0, 0, 0]), shadows: false) {
                Mesh(.plane).size([20, 1, 20])
            }.frame(width: 400, height: 300)
            Button("Hit") { presses += 1 }.frame(width: 80, height: 40).offset(x: 20, y: 20)
            Text("HUD").frame(width: 80, height: 30).onTap { hudTaps += 1 }.offset(x: 300, y: 250)
            Text("label").frame(width: 80, height: 30).offset(x: 200, y: 20)
        }.frame(width: 400, height: 300)
        """)
        func click(_ point: CGPoint) {
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                let event = NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
                if type == .leftMouseDown { view.mouseDown(with: event) } else { view.mouseUp(with: event) }
            }
            view.updateNow()
        }
        click(CGPoint(x: 60, y: 40))
        XCTAssertEqual(view.runtime.value(of: "presses")?.asInt, 1, "the button over the scene gets the click")
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 0)
        click(CGPoint(x: 340, y: 265))
        XCTAssertEqual(view.runtime.value(of: "hudTaps")?.asInt, 1, "an onTap overlay gets the click")
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 0)
        click(CGPoint(x: 240, y: 35))
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 1, "a plain label lets the click through to the scene")
        click(CGPoint(x: 200, y: 160))
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 2, "an open spot taps the scene")
        XCTAssertEqual(view.runtime.value(of: "presses")?.asInt, 1)
    }

    func testTap3DFiresOnReleaseAndADragScrollsWithoutTapping() throws {
        let (view, window, p) = try shown("""
        state taps = 0
        state drags = 0
        state ends = 0
        on tap3d(id, x, y, z) { taps += 1 }
        Scene3D(camera: .perspective(fov: 40, position: [0, 6, 8], target: [0, 0, 0]), shadows: false) {
            Mesh(.plane).size([20, 1, 20]).id("ground")
        }.onDrag { drags += 1
            if ended { ends += 1 } }.frame(width: 400, height: 300)
        """)
        func send(_ type: NSEvent.EventType, _ point: CGPoint, flags: NSEvent.ModifierFlags = []) {
            let event = NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
            switch type {
            case .leftMouseDown: view.mouseDown(with: event)
            case .leftMouseDragged: view.mouseDragged(with: event)
            case .leftMouseUp: view.mouseUp(with: event)
            case .rightMouseDown: view.rightMouseDown(with: event)
            case .rightMouseUp: view.rightMouseUp(with: event)
            default: break
            }
            view.updateNow()
        }
        func value(_ name: String) -> Int { view.runtime.value(of: name)?.asInt ?? -1 }
        let a = CGPoint(x: 200, y: 180)
        send(.leftMouseDown, a)
        XCTAssertEqual(value("taps"), 0, "pressing doesn't walk")
        send(.leftMouseDragged, CGPoint(x: a.x + 2, y: a.y + 1))
        send(.leftMouseUp, CGPoint(x: a.x + 2, y: a.y + 1))
        XCTAssertEqual(value("taps"), 1, "a release within the slop taps")
        XCTAssertEqual(value("drags"), 0)
        send(.leftMouseDown, a)
        send(.leftMouseDragged, CGPoint(x: a.x + 30, y: a.y))
        send(.leftMouseDragged, CGPoint(x: a.x + 60, y: a.y + 10))
        send(.leftMouseUp, CGPoint(x: a.x + 60, y: a.y + 10))
        XCTAssertEqual(value("taps"), 1, "a drag never taps")
        XCTAssertGreaterThanOrEqual(value("drags"), 2, "the drag reaches .onDrag")
        XCTAssertEqual(value("ends"), 1)
        send(.leftMouseDown, a)
        send(.leftMouseDragged, CGPoint(x: a.x + 20, y: a.y))
        send(.leftMouseDragged, a)
        send(.leftMouseUp, a)
        XCTAssertEqual(value("taps"), 1, "dragging away and back is still a drag")
        send(.leftMouseDown, a, flags: .control)
        send(.leftMouseUp, a, flags: .control)
        send(.rightMouseDown, a)
        send(.rightMouseUp, a)
        XCTAssertEqual(value("taps"), 1, "control and right clicks don't tap")
        send(.leftMouseDown, a)
        send(.leftMouseUp, a)
        XCTAssertEqual(value("taps"), 2)
    }

    func testHoverHoldsDuringADragAndWhilePaused() throws {
        let (view, window, p) = try shown("""
        state seen = ""
        state camX = 0.0
        state paused = false
        on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
        Scene3D(camera: .ortho(size: 8, position: [camX, 10, 0.01], target: [camX, 0, 0]), shadows: false) {
            Mesh(.plane).size([60, 1, 60]).hoverable(false)
            Mesh(.box).size([2, 1, 2]).position([-2, 0.5, 0]).id("a")
            Mesh(.box).size([2, 1, 2]).position([2, 0.5, 0]).id("b")
        }.hoverPaused(paused).onDrag { camX = 0 - dx / 50 }.frame(width: 400, height: 300)
        """)
        func settle() {
            view.updateNow()
            p.render(dt: 0)
            for _ in 0..<3 {
                RunLoop.current.run(until: Date().addingTimeInterval(0.01))
                view.updateNow()
            }
        }
        func send(_ type: NSEvent.EventType, _ point: CGPoint) {
            let event = NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: type == .mouseMoved ? 0 : 1, pressure: 1)!
            switch type {
            case .mouseMoved: view.mouseMoved(with: event)
            case .leftMouseDown: view.mouseDown(with: event)
            case .leftMouseDragged: view.mouseDragged(with: event)
            case .leftMouseUp: view.mouseUp(with: event)
            default: break
            }
            settle()
        }
        func seen() -> String { view.runtime.value(of: "seen")?.asString ?? "" }
        func wait(for expected: String) -> String {
            let deadline = Date().addingTimeInterval(2)
            while seen() != expected, Date() < deadline { settle() }
            return seen()
        }
        let c = p.viewProj * F4(-2, 0.5, 0, 1)
        let a = CGPoint(x: CGFloat((c.x / c.w + 1) / 2) * 400, y: CGFloat((1 - c.y / c.w) / 2) * 300)
        send(.mouseMoved, a)
        XCTAssertEqual(wait(for: "[a]"), "[a]")
        send(.leftMouseDown, a)
        for step in 1...8 { send(.leftMouseDragged, CGPoint(x: a.x - CGFloat(step) * 25, y: a.y)) }
        XCTAssertNotEqual(view.runtime.value(of: "camX")?.asDouble ?? 0, 0, "the drag pans the camera")
        XCTAssertEqual(seen(), "[a]", "nothing flickers while the scene slides under the cursor")
        send(.leftMouseUp, CGPoint(x: a.x - 200, y: a.y))
        XCTAssertEqual(wait(for: "[a][b]"), "[a][b]", "the hover catches up once the drag ends")
        view.runtime.set("paused", .bool(true))
        view.runtime.set("camX", .double(0))
        for _ in 0..<5 { settle() }
        XCTAssertEqual(seen(), "[a][b]", ".hoverPaused(true) holds the hover while the document moves the camera")
        view.runtime.set("paused", .bool(false))
        XCTAssertEqual(wait(for: "[a][b][a]"), "[a][b][a]", "releasing it rechecks")
    }

    func testNewPanelsStayHiddenUntilTheSceneHasPlacedThem() throws {
        for mode in [".layers", ".texture"] {
            let doc = try LoomCompiler.compile("""
            state show = false
            Scene3D(camera: .perspective(fov: 40, position: [0, 6, 8], target: [0, 0, 0]), shadows: false) {
                Mesh(.plane).size([20, 1, 20])
                Mesh(.box).position([0, 1, 0]).spin([0, 90, 0])
                if show {
                    Panel3D(\(mode), width: 2) { Text("ring").padding(8).background("#ffffff") }.position([3, 0.05, 1]).rotation([-90, 0, 0])
                }
            }.frame(width: 400, height: 300)
            """)
            let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 400, height: 300), trust: .app)
            view.startSources()
            view.updateNow()
            let p = try XCTUnwrap(view.plugin(LoomScenePlugin.self))
            p.render(dt: 0)
            view.runtime.set("show", .bool(true))
            view.updateNow()
            var panel: Element?
            view.runtime.root?.forEachDescendant { e in if panel == nil, e.style.panel3d != .null { panel = e } }
            let layer = try XCTUnwrap(panel?.renderObject as? CALayer, mode)
            XCTAssertFalse(!layer.isHidden && CATransform3DIsIdentity(layer.transform), "\(mode): a new panel never shows at its 2D frame before the scene places it")
            XCTAssertNotNil(p.hitTransform(for: try XCTUnwrap(panel)))
            p.render(dt: 0)
            if mode == ".layers" { XCTAssertNotEqual(layer.transform.m11, 0, "placed in 3D on the scene's next frame") }
        }
    }

    func testOnlyInteractivePanelContentBlocksScenePointerEvents() throws {
        let (view, window, p) = try shown("""
        state seen = ""
        state taps = ""
        state pressed = 0
        on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
        on tap3d(id, x, y, z) { taps = taps + "[" + id + "]" }
        Scene3D(camera: .ortho(size: 8, position: [0, 10, 0.01], target: [0, 0, 0]), shadows: false) {
            Mesh(.plane).size([40, 1, 40]).hoverable(false)
            Mesh(.box).size([2, 1, 2]).position([-2.5, 0.5, 0]).id("bed")
            Mesh(.box).size([2, 1, 2]).position([0, 0.5, 0]).id("well")
            Mesh(.box).size([2, 1, 2]).position([2.5, 0.5, 0]).id("barn")
            Panel3D(.layers, width: 1.6, depth: .front) { Text("Ann Lee").padding(6).background("#000000").foreground("#ffffff") }.position([-2.5, 1.2, 0]).rotation([-90, 0, 0])
            Panel3D(.layers, width: 1.6, depth: .front) { Button("Sell") { pressed += 1 }.padding(6) }.position([0, 1.2, 0]).rotation([-90, 0, 0])
            Panel3D(.layers, width: 1.6, depth: .front) { Button("Pass") { pressed += 10 }.padding(6) }.position([2.5, 1.2, 0]).rotation([-90, 0, 0]).hoverable(false)
        }.frame(width: 400, height: 300)
        """)
        view.updateNow()
        func send(_ type: NSEvent.EventType, _ point: CGPoint) {
            let event = NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: type == .mouseMoved ? 0 : 1, pressure: 1)!
            switch type {
            case .mouseMoved: view.mouseMoved(with: event)
            case .leftMouseDown: view.mouseDown(with: event)
            case .leftMouseUp: view.mouseUp(with: event)
            default: break
            }
            view.updateNow()
        }
        func screen(_ x: Float) -> CGPoint {
            let c = p.viewProj * F4(x, 1.2, 0, 1)
            return CGPoint(x: CGFloat((c.x / c.w + 1) / 2) * 400, y: CGFloat((1 - c.y / c.w) / 2) * 300)
        }
        func value(_ name: String) -> String { view.runtime.value(of: name)?.asString ?? "" }
        send(.mouseMoved, screen(-2.5))
        XCTAssertEqual(value("seen"), "[bed]", "a plain-text plate doesn't hide the bed behind it")
        send(.leftMouseDown, screen(-2.5))
        send(.leftMouseUp, screen(-2.5))
        XCTAssertEqual(value("taps"), "[bed]")
        send(.mouseMoved, screen(0))
        XCTAssertEqual(value("seen"), "[bed][]", "a button in a panel takes the pointer")
        send(.leftMouseDown, screen(0))
        send(.leftMouseUp, screen(0))
        XCTAssertEqual(view.runtime.value(of: "pressed")?.asInt, 1)
        XCTAssertEqual(value("taps"), "[bed]")
        send(.mouseMoved, screen(2.5))
        XCTAssertEqual(value("seen"), "[bed][][barn]", ".hoverable(false) on a panel lets the pointer through")
        send(.leftMouseDown, screen(2.5))
        send(.leftMouseUp, screen(2.5))
        XCTAssertEqual(value("taps"), "[bed][barn]")
    }

    func testHover3DRunsOnlyWhenTheHoveredNodeChanges() throws {
        let (view, window, p) = try shown("""
        state seen = ""
        on hover3d(id, x, y, z) { seen = seen + "[" + id + "]" }
        ZStack(alignment: .topLeading) {
            Scene3D(camera: .ortho(size: 8, position: [0, 10, 0.01], target: [0, 0, 0]), shadows: false) {
                Mesh(.plane).size([20, 1, 20]).hoverable(false)
                Mesh(.box).size([2, 1, 2]).position([-2, 0.5, 0]).id("a")
                Mesh(.box).size([2, 1, 2]).position([2, 0.5, 0]).id("b")
                Group { Mesh(.box).size([1, 1, 1]).position([0, 0.5, 3]).id("ghost") }.hoverable(false)
            }.frame(width: 400, height: 300)
            Button("Menu") { }.frame(width: 120, height: 60).offset(x: 10, y: 230)
        }.frame(width: 400, height: 300)
        """)
        func screen(_ x: Float, _ z: Float) -> CGPoint {
            let c = p.viewProj * F4(x, 0.5, z, 1)
            return CGPoint(x: CGFloat((c.x / c.w + 1) / 2) * 400, y: CGFloat((1 - c.y / c.w) / 2) * 300)
        }
        func move(_ point: CGPoint?) {
            if let point {
                let event = NSEvent.mouseEvent(with: .mouseMoved, location: view.convert(point, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0)!
                view.mouseMoved(with: event)
            } else {
                let event = NSEvent.enterExitEvent(with: .mouseExited, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil)!
                view.mouseExited(with: event)
            }
            view.updateNow()
        }
        func seen() -> [String] {
            let log = view.runtime.value(of: "seen")?.asString ?? ""
            return log.split(separator: "]", omittingEmptySubsequences: true).map { String($0.dropFirst()) }
        }
        let a = screen(-2, 0), b = screen(2, 0)
        move(a)
        move(CGPoint(x: a.x + 3, y: a.y + 2))
        move(CGPoint(x: a.x - 2, y: a.y + 1))
        XCTAssertEqual(seen(), ["a"], "moving within one node updates the document once")
        move(b)
        XCTAssertEqual(seen(), ["a", "b"])
        move(screen(-6, -3))
        XCTAssertEqual(seen(), ["a", "b", ""], "a non-hoverable ground reads as nothing")
        move(screen(0, 3))
        XCTAssertEqual(seen(), ["a", "b", ""], "a node in a non-hoverable group stays silent")
        move(a)
        move(CGPoint(x: 70, y: 260))
        XCTAssertEqual(seen(), ["a", "b", "", "a", ""], "a button above the scene hides what is behind it")
        move(a)
        move(nil)
        XCTAssertEqual(seen(), ["a", "b", "", "a", "", "a", ""], "leaving the view clears the hover")
    }

    static let walkingPanels = """
    state x = 0.0
    state bubble = false
    Scene3D(camera: .perspective(fov: 40, position: [0, 6, 12], target: [0, 0, 0]), shadows: false) {
        Light(.ambient, intensity: 0.6)
        Mesh(.plane).size([20, 1, 20])
        Mesh(.box).size(0.4).position([x, 1.7, 0]).id("marker")
        Panel3D(.layers, width: 2, depth: .front) {
            VStack(spacing: 1) {
                if bubble { Text("wan!").padding(4) }
                Text("REDO").padding(4)
            }
        }.position([x, 1.7, 0])
        Panel3D(.texture, width: 2) { Text("TEX").padding(4) }.position([x, 3, 1])
        Group {
            Panel3D(.layers, width: 2) { Text("NESTED").padding(4) }.position([x, 0, 0])
        }.position([0, 2, -1])
    }.frame(width: 400, height: 300)
    """

    func testPanelsFollowTheirPositionEveryUpdate() throws {
        let v = try view(SceneVisibilityAndPanelTests.walkingPanels)
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        p.render(dt: 0)
        for step in 1...6 {
            let x = Double(step) * 0.75
            v.runtime.set("x", .double(x))
            if step == 3 { v.runtime.set("bubble", .bool(true)) }
            v.updateNow()
            p.render(dt: 0)
            let marker = try XCTUnwrap(p.scene.node("marker"))
            let layers = try XCTUnwrap(panelNode(p, "REDO"))
            let texture = try XCTUnwrap(panelNode(p, "TEX"))
            let nested = try XCTUnwrap(panelNode(p, "NESTED"))
            XCTAssertEqual(nested.worldPosition.x, Float(x), accuracy: 1e-4, "a panel inside a group moves with its position at step \(step)")
            XCTAssertEqual(nested.worldPosition.y, 2, accuracy: 1e-4)
            XCTAssertEqual(marker.worldPosition.x, Float(x), accuracy: 1e-4)
            XCTAssertEqual(layers.worldPosition.x, Float(x), accuracy: 1e-4, "a .layers panel moves with its position at step \(step)")
            XCTAssertEqual(texture.worldPosition.x, Float(x), accuracy: 1e-4, "a .texture panel moves with its position at step \(step)")
        }
    }

    func testPanelLayerIsProjectedAtItsNode() throws {
        let v = try view(SceneVisibilityAndPanelTests.walkingPanels)
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        p.render(dt: 0)
        v.runtime.set("x", .double(2.5))
        v.updateNow()
        p.render(dt: 0)
        let layers = try XCTUnwrap(panelNode(p, "REDO"))
        let e = try XCTUnwrap(layers.element)
        let placement = try XCTUnwrap(p.placements[ObjectIdentifier(e)])
        let m = placement.transform
        let f = e.frame
        let w = Float(p.size.width), h = Float(p.size.height)
        let clip = p.viewProj * F4(2.5, 1.7, 0, 1)
        let expected = SIMD2<Float>((clip.x / clip.w + 1) * w / 2, (1 - clip.y / clip.w) * h / 2)
        let centre = SIMD2<Float>(Float(m.m41 / m.m44) + Float(f.midX), Float(m.m42 / m.m44) + Float(f.midY))
        XCTAssertEqual(centre.x, expected.x, accuracy: 0.5)
        XCTAssertEqual(centre.y, expected.y, accuracy: 0.5)
    }

    static let hiddenGroup = """
    state shown = false
    state fade = 0.0
    Scene3D(camera: .perspective(fov: 40, position: [0, 6, 12], target: [0, 0, 0]), shadows: false) {
        Light(.ambient, intensity: 0.6)
        Mesh(.box).position([-3, 0.5, 0]).id("always")
        Group {
            Mesh(.sphere).position([0, 0.5, 0]).id("ball")
            Group {
                Mesh(.box).position([2, 0.5, 0]).id("deep")
                Light(.point, intensity: 2).position([2, 2, 0]).id("lamp")
            }
            Panel3D(.layers, width: 2) { Text("HIDDEN").padding(4) }.position([0, 2, 0])
            Panel3D(.texture, width: 2) { Text("HIDDENTEX").padding(4) }.position([0, 3, 0])
        }.visible(shown).id("group")
    }.frame(width: 400, height: 300)
    """

    func testInvisibleGroupHidesEveryDescendant() throws {
        let v = try view(SceneVisibilityAndPanelTests.hiddenGroup)
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        p.render(dt: 0)
        let ball = try XCTUnwrap(p.scene.node("ball"))
        let deep = try XCTUnwrap(p.scene.node("deep"))
        let lamp = try XCTUnwrap(p.scene.node("lamp"))
        XCTAssertFalse(ball.hasBounds, "a mesh inside an invisible group isn't drawn")
        XCTAssertFalse(deep.hasBounds, "a mesh in a nested group inside an invisible group isn't drawn")
        XCTAssertFalse(lamp.shown, "a light inside an invisible group doesn't light the scene")
        XCTAssertTrue(try XCTUnwrap(p.scene.node("always")).hasBounds)
        XCTAssertNil(p.scene.pick(origin: F3(0, 5, 0), direction: F3(0, -1, 0)), "hidden nodes can't be picked")
        XCTAssertNil(p.scene.pick(origin: F3(2, 5, 0), direction: F3(0, -1, 0)))
        let hiddenLayers = try XCTUnwrap(panelNode(p, "HIDDEN"))
        let hiddenTexture = try XCTUnwrap(panelNode(p, "HIDDENTEX"))
        XCTAssertFalse(hiddenLayers.shown)
        XCTAssertFalse(hiddenTexture.shown)
        let layerElement = try XCTUnwrap(hiddenLayers.element)
        XCTAssertEqual(p.placements[ObjectIdentifier(layerElement)]?.visible, false, "a .layers panel in an invisible group is hidden")
        XCTAssertEqual(p.placements[ObjectIdentifier(layerElement)]?.hittable, false, "and can't be clicked")
        XCTAssertEqual((layerElement.renderObject as? CALayer)?.isHidden, true)

        v.runtime.set("shown", .bool(true))
        v.updateNow()
        p.render(dt: 0)
        XCTAssertTrue(ball.hasBounds)
        XCTAssertTrue(deep.hasBounds)
        XCTAssertTrue(lamp.shown)
        XCTAssertEqual(p.scene.pick(origin: F3(0, 5, 0), direction: F3(0, -1, 0))?.id, "ball")
        XCTAssertEqual(p.placements[ObjectIdentifier(layerElement)]?.visible, true)
        XCTAssertTrue(hiddenTexture.shown)

        v.runtime.set("shown", .bool(false))
        v.updateNow()
        p.render(dt: 0)
        XCTAssertFalse(ball.hasBounds, "hiding the group again without a structural change hides its children")
        XCTAssertFalse(deep.hasBounds)
        XCTAssertNil(p.scene.pick(origin: F3(0, 5, 0), direction: F3(0, -1, 0)))
    }

    func testGroupWithOnlyHiddenChildrenHasNoBounds() throws {
        let v = try view("""
        state shown = false
        Scene3D(camera: .perspective(fov: 40, position: [0, 6, 12], target: [0, 0, 0]), shadows: false) {
            Group {
                Mesh(.box).position([0, 0.5, 0]).id("child")
            }.position([1, 0, 0]).visible(shown).id("parent")
        }.frame(width: 400, height: 300)
        """)
        let p = try XCTUnwrap(v.plugin(LoomScenePlugin.self))
        p.render(dt: 0)
        XCTAssertFalse(try XCTUnwrap(p.scene.node("child")).hasBounds)
        XCTAssertFalse(try XCTUnwrap(p.scene.node("parent")).hasBounds, "a group with only hidden children has no bounds")
    }
}
