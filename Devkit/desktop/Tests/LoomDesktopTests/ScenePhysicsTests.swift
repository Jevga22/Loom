@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ScenePhysicsTests: SceneTestCase {
    override var size: CGSize { CGSize(width: 96, height: 96) }

    private func advance(_ screen: Screen, seconds: Int) {
        let start = screen.clock.advanced
        for step in 1...(60 * seconds) { screen.clock.advance(to: start + Double(step) / 60) }
        screen.frame(screen.size, scale: 1, time: screen.clock.advanced)
    }

    func testTheMotorTurnsTheBladeWhileTheHingeHoldsItsCentre() throws {
        let screen = try open("""
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10]), shadows: false) {
            Mesh(.box).size([3, 0.5, 0.5]).material(.unlit("#ff0000")).body3d(.dynamic)
                .joint3d(kind: .hinge, axis: [0, 0, 1], motor: 90, force: 500).id("blade")
        }.frame(width: 96, height: 96)
        """)
        func red(_ x: Int) throws -> UInt8 {
            let frame = try XCTUnwrap(screen.scenes?.picture(0))
            return frame.pixels[(48 * frame.width + x) * 4]
        }
        XCTAssertEqual(try red(72), 255)
        advance(screen, seconds: 1)
        XCTAssertEqual(try red(48), 255)
        XCTAssertEqual(try red(72), 0)
    }

    func testAppearanceCommandsAndFixedTicksStayWithTheRightScene() throws {
        let screen = try open("""
        import g3d
        state extra = false
        state mass = 0.0
        state elapsed = 0.0
        state x = 0.0
        state y = 0.0
        state ticks = 0
        on fixedTick(dt) {
            let b = g3d.body("pod")
            g3d.force("pod", [0, 9.81 * b.mass, 0])
            elapsed = g3d.fixedTime()
            x = b.position[0]
            y = b.position[1]
            ticks += 1
        }
        VStack(spacing: 0) {
            if extra { Scene3D { Mesh(.box) }.frame(width: 96, height: 24) }
            Scene3D(shadows: false) {
                Mesh(.sphere).position([0, 1, 0]).body3d(.custom, mass: 2).id("pod")
            }.frame(width: 96, height: 64).onAppear {
                mass = g3d.body("pod").mass
                g3d.push("pod", 3, 0, 0)
            }
        }
        """)
        XCTAssertEqual(screen.runtime.value(of: "mass")?.asDouble ?? 0, 2, accuracy: 0.001)
        for step in 1...20 {
            if step == 11 { screen.runtime.set("extra", .bool(true)) }
            screen.frame(screen.size, scale: 1, time: Double(step) / 60)
        }
        XCTAssertEqual(screen.runtime.value(of: "ticks")?.asInt, 20)
        XCTAssertEqual(screen.runtime.value(of: "elapsed")?.asDouble ?? 0, 20.0 / 60, accuracy: 0.001)
        XCTAssertGreaterThan(screen.runtime.value(of: "x")?.asDouble ?? 0, 0.7)
        XCTAssertEqual(screen.runtime.value(of: "y")?.asDouble ?? 0, 1, accuracy: 0.001)
    }

    func testAClickSendsTheCharacterToThePointWithTheCameraBehindIt() throws {
        let screen = try open("""
        import g3d
        state path = 0
        on arrive3d(id) { emit("arrived", id) }
        VStack(spacing: 0) {
            Scene3D(camera: .follow("hero", offset: [0, 6, 10], deadZone: [2, 0, 2], shake: 0.4), shadows: false) {
                Mesh(.plane).size([30, 1, 30]).navmesh().body3d(.static)
                Mesh(.cylinder).position([0, 1, 0]).body3d(.character).id("hero")
            }.frame(width: 96, height: 76).onAppear { path = count(g3d.navPath(0, 0, 0, 8, 0, -8) ?? []) }
            Rect().fill("#ffffff").frame(width: 96, height: 20).onTap { g3d.navigate("hero", 8, 0, -8); g3d.cameraShake(0.6) }
        }
        """)
        events = []
        let scenes = try XCTUnwrap(screen.scenes)
        func play(_ seconds: Int) {
            let start = screen.clock.advanced
            for step in 1...(60 * 240) where step <= 60 * seconds || scenes.isRunning {
                screen.clock.advance(to: start + Double(step) / 60)
                screen.frame(screen.size, scale: 1, time: screen.clock.advanced)
            }
        }
        XCTAssertEqual(screen.runtime.value(of: "path"), .int(2))
        play(2)
        XCTAssertFalse(scenes.isRunning)
        let resting = try XCTUnwrap(scenes.picture(0)).pixels
        screen.click(CGPoint(x: 48, y: 86))
        screen.frame(screen.size, scale: 1, time: screen.clock.advanced)
        XCTAssertTrue(scenes.isRunning)
        play(8)
        XCTAssertEqual(events, ["arrived hero"])
        XCTAssertFalse(scenes.isRunning)
        XCTAssertFalse(try XCTUnwrap(scenes.picture(0)).pixels == resting)
    }

    func testDraggingAPhysicsBodyMovesItAndReleaseEndsTheGrab() throws {
        let screen = try open("""
        import g3d
        state x = 0.0
        state drags = 0
        on check() { x = g3d.position("cube")[0] }
        on stop() { g3d.setVelocity("cube", 0, 0, 0) }
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10]), gravity: [0, 0, 0], shadows: false) {
            Mesh(.box).size(1).position([0, 0, 0]).body3d(.dynamic, drag: true).id("cube")
        }.frame(width: 96, height: 96).onDrag { drags += 1 }
        """)
        screen.down(CGPoint(x: 48, y: 48), button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: 80, y: 48), held: true)
        screen.frame(screen.size, scale: 1, time: 0.02)
        advance(screen, seconds: 1)
        _ = screen.runtime.handle("check", [])
        XCTAssertGreaterThan(screen.runtime.value(of: "x")?.asDouble ?? 0, 0.5)
        screen.up(CGPoint(x: 80, y: 48), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(screen.runtime.value(of: "drags"), .int(0))
        _ = screen.runtime.handle("stop", [])
        let releasedX = screen.runtime.value(of: "x")?.asDouble ?? 0
        screen.move(CGPoint(x: 10, y: 48), held: true)
        advance(screen, seconds: 1)
        _ = screen.runtime.handle("check", [])
        XCTAssertEqual(screen.runtime.value(of: "x")?.asDouble ?? 0, releasedX, accuracy: 0.05)
    }
}
