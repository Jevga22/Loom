import AppKit
import Loom3D
import LoomCompiler
import LoomCore
@_spi(LoomTools) @testable import LoomUI
import XCTest

final class RustSceneLayerTests: XCTestCase {
    override func setUp() {
        super.setUp()
        Loom3D.install()
    }

    private func open(_ source: String, trust: LoomTrust = .app, budget: LoomEffectBudget? = nil) throws -> (view: LoomView, window: NSWindow) {
        let view = LoomView(document: try LoomCompiler.compile(source), frame: CGRect(x: 0, y: 0, width: 400, height: 300), trust: trust, rendersInitially: false)
        view.effectBudget = budget
        let window = NSWindow(contentRect: view.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = view
        window.orderFrontRegardless()
        addTeardownBlock { window.close() }
        update(view)
        return (view, window)
    }

    private func update(_ view: LoomView) {
        view.updateNow()
        view.layer?.sublayers?.forEach { $0.layoutIfNeeded() }
        CATransaction.flush()
    }

    func testEverySceneIsShownByTheRustPage() throws {
        for content in ["Mesh(.box)", "Model(\"star.glb\")", "Emitter3D(image: \"resource:particles.png\", rate: 10)",
                        "Panel3D(.texture, width: 2) { Rect().frame(width: 40, height: 40) }"] {
            for budget in [nil, .plugin] as [LoomEffectBudget?] {
                let view = try open("Scene3D(shadows: false) { \(content) }.frame(width: 200, height: 120)", budget: budget).view
                XCTAssertEqual(view.rustPage?.isLive, true, content)
                XCTAssertTrue(view.rustDeferredLayout, content)
                XCTAssertNil(view.plugin(LoomScenePlugin.self), content)
            }
        }
    }

    func testOnlyDocumentsOfTheAppReadItsModels() throws {
        var asked: Set<String> = []
        Loom3D.modelLoader = { name, _ in asked.insert(name) }
        defer { Loom3D.modelLoader = nil }
        for (trust, seconds) in [(LoomTrust.user, 0.5), (.app, 5)] {
            let view = try open("Scene3D(shadows: false) { Model(\"\(trust).glb\") }.frame(width: 200, height: 120)", trust: trust).view
            let deadline = Date().addingTimeInterval(seconds)
            while asked.isEmpty, Date() < deadline {
                RunLoop.main.run(until: Date().addingTimeInterval(0.01))
                update(view)
            }
        }
        XCTAssertEqual(asked, ["app.glb"])
    }

    func testAViewModelSourceOwnsBothHitsAndMisses() throws {
        final class Models: LoomModelAssetSource {
            let modelAssetScope = "local"
            func modelPayloadData(named name: String) -> Data? {
                name == "here" ? Data([1, 2, 3]) : nil
            }
        }
        let previous = Loom3D.modelLoader
        defer { Loom3D.modelLoader = previous }
        Loom3D.modelLoader = { _, _ in XCTFail("An explicit source must not fall through to the app") }
        let document = try LoomCompiler.compile("Scene3D(shadows: false) { Mesh(.box) }")
        for trust in [LoomTrust.app, .user] {
            let view = LoomView(document: document, models: Models(), trust: trust, rendersInitially: false)
            let load = try XCTUnwrap(view.sceneModel)
            var answers: [Data?] = []
            load("here") { answers.append($0) }
            load("missing") { answers.append($0) }
            XCTAssertEqual(answers, [Data([1, 2, 3]), nil])
            withExtendedLifetime(view) {}
        }
    }

    func testGameKeysReachTheSceneOnceOnPressAndRelease() throws {
        let (view, window) = try open("""
        state keys = []
        on key(name, down) { keys = keys + [[name, down]] }
        Scene3D(shadows: false) { Mesh(.box) }.frame(width: 200, height: 120)
        """)
        for down in [true, false] {
            let event = try XCTUnwrap(NSEvent.keyEvent(with: down ? .keyDown : .keyUp, location: .zero, modifierFlags: [],
                                                        timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                                        characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13))
            view.routeGameKey(event, down: down)
        }
        XCTAssertEqual(view.runtime.value(of: "keys"), .list([.list([.string("w"), .bool(true)]), .list([.string("w"), .bool(false)])]))
    }

    func testOnlyTheSceneThatTookThePressReceivesTheDragAndRelease() throws {
        let (view, window) = try open("""
        state turns = 0
        state taps = 0
        on tap3d(id, x, y, z) { taps += 1 }
        HStack(spacing: 0) {
            Button("Other") {}.frame(width: 100, height: 300)
            Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {
                Mesh(.box).size(2).id("cube")
            }.frame(width: 300, height: 300).onDrag { turns += 1 }.onLook { }
        }
        """)
        func mouse(_ type: NSEvent.EventType, _ x: CGFloat) throws -> NSEvent {
            try XCTUnwrap(NSEvent.mouseEvent(with: type, location: view.convert(CGPoint(x: x, y: 150), to: nil), modifierFlags: [],
                                             timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                             context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        }
        view.mouseDown(with: try mouse(.leftMouseDown, 250))
        view.mouseDown(with: try mouse(.leftMouseDown, 50))
        view.mouseDragged(with: try mouse(.leftMouseDragged, 300))
        view.mouseUp(with: try mouse(.leftMouseUp, 250))
        update(view)
        XCTAssertEqual(view.runtime.value(of: "turns")?.asInt, 0)
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 0)
        view.mouseDown(with: try mouse(.leftMouseDown, 250))
        view.mouseDragged(with: try mouse(.leftMouseDragged, 300))
        view.mouseUp(with: try mouse(.leftMouseUp, 300))
        update(view)
        XCTAssertGreaterThan(view.runtime.value(of: "turns")?.asInt ?? 0, 0)
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 0)
        view.mouseDown(with: try mouse(.leftMouseDown, 250))
        view.mouseUp(with: try mouse(.leftMouseUp, 250))
        update(view)
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 1)
    }

    func testUnchangedHoverGivesTheHostNoUpdate() throws {
        let view = try open("""
        state hits = 0
        on hover3d(id, x, y, z) { hits += 1 }
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10])) {
            Mesh(.box).size(2).id("cube")
        }.frame(width: 400, height: 300)
        """).view
        let page = try XCTUnwrap(view.rustPage)
        XCTAssertNotNil(page.scenePointer(3, CGPoint(x: 200, y: 150)))
        let renders = view.renderer.renders
        XCTAssertNil(page.scenePointer(3, CGPoint(x: 201, y: 150)))
        XCTAssertEqual(view.renderer.renders, renders)
        XCTAssertEqual(view.runtime.value(of: "hits")?.asInt, 1)
    }

    func testEscapeReleasesCaptureAndAnUnusedKeyReachesThePage() throws {
        let (view, window) = try open("""
        state keys = ""
        on key(name) { keys = keys + name + "," }
        Scene3D(shadows: false) { Mesh(.box) }.frame(width: 400, height: 300)
        """)
        var released = 0
        view.pointerLockState = LoomPointerLock(element: view.runtime.root, point: .zero, window: window,
                                                capture: LoomPointerCapture(lock: {}, unlock: { released += 1 }))
        defer { view.releasePointerLock() }
        XCTAssertTrue(view.pointerLocked)
        func key(_ code: UInt16, _ characters: String) throws -> NSEvent {
            try XCTUnwrap(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
                                           windowNumber: window.windowNumber, context: nil, characters: characters,
                                           charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code))
        }
        view.keyDown(with: try key(53, "\u{1b}"))
        XCTAssertFalse(view.pointerLocked)
        XCTAssertEqual(released, 1)
        view.routeGameKey(try key(0, "a"), down: true)
        XCTAssertEqual(view.runtime.value(of: "keys"), .string("escape,a,"))
    }

    func testControlAndRightClicksDoNotTapAScene() throws {
        let (view, window) = try open("""
        state taps = 0
        state menus = 0
        on tap3d(id, x, y, z) { taps += 1 }
        Scene3D(camera: .perspective(fov: 40, position: [0, 6, 8], target: [0, 0, 0]), shadows: false) {
            Mesh(.plane).size([20, 1, 20]).id("ground")
        }.frame(width: 400, height: 300).onMenu { menus += 1 }
        """)
        func event(_ type: NSEvent.EventType, _ flags: NSEvent.ModifierFlags = []) throws -> NSEvent {
            try XCTUnwrap(NSEvent.mouseEvent(with: type, location: view.convert(CGPoint(x: 200, y: 180), to: nil), modifierFlags: flags,
                                             timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                                             eventNumber: 0, clickCount: 1, pressure: 1))
        }
        view.mouseDown(with: try event(.leftMouseDown, .control))
        view.mouseUp(with: try event(.leftMouseUp, .control))
        XCTAssertEqual(view.runtime.value(of: "menus")?.asInt, 1)
        view.rightMouseDown(with: try event(.rightMouseDown))
        view.rightMouseUp(with: try event(.rightMouseUp))
        update(view)
        XCTAssertEqual(view.runtime.value(of: "menus")?.asInt, 2)
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 0)
        view.mouseDown(with: try event(.leftMouseDown))
        view.mouseUp(with: try event(.leftMouseUp))
        update(view)
        XCTAssertEqual(view.runtime.value(of: "taps")?.asInt, 1)
    }
}
