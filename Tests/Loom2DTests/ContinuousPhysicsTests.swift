import CLoomBridge
import XCTest
import AppKit
@_spi(Benchmark) @testable import Loom2D
import LoomCompiler
import LoomCore
import LoomUI

final class ContinuousPhysicsTests: Loom2DTestCase {
    func game(_ source: String, budget: LoomEffectBudget = .pluginGame, focused: Bool = true,
              size: CGSize = CGSize(width: 400, height: 400)) throws -> (LoomView, LoomPhysicsPlugin) {
        let doc = try LoomCompiler.compile(source)
        let v = LoomView(document: doc, frame: NSRect(origin: .zero, size: size), trust: .user, rendersInitially: false)
        addTeardownBlock { _ = v }
        v.effectBudget = budget
        let p = try XCTUnwrap(v.plugin(LoomPhysicsPlugin.self))
        p.isFocused = { _ in focused }
        v.updateNow()
        return (v, p)
    }

    func run(_ p: LoomPhysicsPlugin, seconds: Double, fps: Double = 30) {
        for _ in 0..<Int((seconds * fps).rounded()) { p.tick(1 / fps) }
    }

    let walker = """
    import p2d
    state arrived = ""
    on go() { }
    on arrive(id) { arrived = id }
    Physics(continuous: true, gravity: [0, 0], bounds: true) {
        Rect().frame(width: 20, height: 20).offset(x: 40, y: 190).body(.dynamic, fixedRotation: true).id("cow")
    }.frame(width: 400, height: 400)
    """

    func testAContinuousWorldKeepsRunningPastTheOneShotCap() throws {
        let (_, p) = try game(walker)
        XCTAssertTrue(p.usage.continuous)
        XCTAssertTrue(p.usage.continuous)
        p.perform("p2d.velocity", [.string("cow"), .int(20), .int(0)])
        XCTAssertTrue(p.usage.running)
        run(p, seconds: 5)
        XCTAssertTrue(p.usage.running, "a focused game page runs past the 2 s one-shot cap")
        XCTAssertFalse(p.frozen)
        XCTAssertGreaterThan(p.usage.steps, Int(LoomEffectBudget.plugin.runSteps))
    }

    func testContinuousFallsBackToOneShotRunsWithoutTheGameBudget() throws {
        let (_, p) = try game(walker, budget: .plugin)
        XCTAssertFalse(p.usage.continuous, "only page, tab and emptyChat views grant continuous physics")
        p.perform("p2d.velocity", [.string("cow"), .int(20), .int(0)])
        run(p, seconds: 2.5)
        XCTAssertTrue(p.frozen, "elsewhere the same document runs one-shot effects")
    }

    func testContinuousWorldsCapMovingAndStaticBodiesFramesAndSteps() throws {
        let (_, p) = try game("""
        state moving = range(100)
        state fixed = range(300)
        Physics(continuous: true, hz: 240, substeps: 8) {
            for i in moving key i { Rect().frame(width: 3, height: 3).offset(x: (i % 50) * 6, y: (i / 50) * 6).body(.dynamic) }
            for i in fixed key i { Rect().frame(width: 1, height: 1).offset(x: (i % 100) * 3, y: 200 + (i / 100) * 3).body(.static) }
        }.frame(width: 400, height: 400)
        """)
        let game = try XCTUnwrap(LoomEffectBudget.pluginGame.continuous)
        XCTAssertEqual(p.usage.moving, game.movingBodies)
        XCTAssertEqual(p.usage.bodies - p.usage.moving, game.staticBodies)
        XCTAssertGreaterThan(p.usage.refused, 0)
        XCTAssertEqual(p.usage.fps, game.framesPerSecond)
        XCTAssertLessThanOrEqual(Double(p.usage.hz), game.stepHz)
        XCTAssertLessThanOrEqual(p.usage.substeps, 4)
        XCTAssertLessThanOrEqual(Int(p.usage.maxSteps), LoomEffectBudget.pluginGame.stepsPerFrame)
    }

    func testContinuousPausesWithoutFocusAndResumesWhenFocusReturns() throws {
        let (_, p) = try game(walker)
        p.perform("p2d.velocity", [.string("cow"), .int(20), .int(0)])
        run(p, seconds: 0.5)
        var focused = false
        p.isFocused = { _ in focused }
        let x = try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble)
        p.tick(1 / 30)
        XCTAssertFalse(p.usage.running, "another app or window in front stops the clock")
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsFocus)
        XCTAssertEqual(try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble), x, "nothing steps while the page isn't focused")
        p.tick(1 / 30)
        XCTAssertEqual(try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble), x)
        focused = true
        NotificationCenter.default.post(name: NSApplication.didBecomeActiveNotification, object: nil)
        XCTAssertTrue(p.usage.running, "focus coming back resumes the game without a click")
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsLive)
    }

    func testAPageWithoutAWindowYetSubscribesButNeverStepsUnfocused() throws {
        let (_, p) = try game(walker, focused: false)
        p.perform("p2d.velocity", [.string("cow"), .int(20), .int(0)])
        XCTAssertTrue(p.usage.running, "a page that isn't in a window yet waits for the frame clock, which runs only on screen")
        let x = try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble)
        p.tick(1 / 30)
        XCTAssertEqual(try XCTUnwrap(p.query("p2d.body", [.string("cow")]).asRecord?["x"]?.asDouble), x, "a frame without focus doesn't step")
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsFocus)
    }

    func testContinuousPausesAfterIdleTimeAndResumesOnUserInput() throws {
        let (v, p) = try game(walker)
        let game = try XCTUnwrap(LoomEffectBudget.pluginGame.continuous)
        p.perform("p2d.velocity", [.string("cow"), .int(5), .int(0)])
        run(p, seconds: game.idleSeconds + 1)
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsIdle)
        XCTAssertFalse(p.usage.running)
        XCTAssertTrue(p.frozen)
        p.perform("p2d.velocity", [.string("cow"), .int(50), .int(0)])
        XCTAssertFalse(p.usage.running, "the document can't wake an idle game by itself")
        XCTAssertTrue(v.handle("go", directInput: true))
        v.updateNow()
        XCTAssertTrue(p.usage.running, "a click, key or command resumes it")
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsLive)
    }

    func testContinuousPausesWhenItSpendsTooMuchTimePerSecond() throws {
        let (v, p) = try game(walker)
        v.effectBudget?.continuous?.cpuMillisecondsPerSecond = 0
        v.updateNow()
        p.perform("p2d.velocity", [.string("cow"), .int(5), .int(0)])
        let game = try XCTUnwrap(LoomEffectBudget.pluginGame.continuous)
        run(p, seconds: Double(game.overBudgetSecondsToPause) + 0.5)
        XCTAssertEqual(Int(p.runStats.pause), LoomPhysicsCPU)
        XCTAssertFalse(p.usage.running)
        XCTAssertGreaterThan(p.runStats.cpu, try XCTUnwrap(v.effectBudget?.continuous?.cpuMillisecondsPerSecond) * LoomEffectBudget.unoptimizedSlowdown)
        XCTAssertTrue(v.handle("go", directInput: true))
        v.updateNow()
        XCTAssertTrue(p.usage.running)
    }

    func testAHiddenContinuousViewRunsNoFrames() throws {
        let (v, p) = try game(walker)
        p.perform("p2d.velocity", [.string("cow"), .int(20), .int(0)])
        XCTAssertTrue(p.usage.running)
        XCTAssertFalse(v.frameClockRunning, "a view in no window, or a hidden or occluded one, gets no frames")
    }

    private func sample(_ p: LoomPhysicsPlugin, _ id: String, velocity: Bool = false) -> SIMD2<Float> {
        let body = p.query("p2d.body", [.string(id)]).asRecord
        let x = body?[velocity ? "vx" : "x"]?.asDouble
        let y = body?[velocity ? "vy" : "y"]?.asDouble
        XCTAssertNotNil(x)
        XCTAssertNotNil(y)
        return SIMD2<Float>(Float(x ?? .nan), Float(y ?? .nan))
    }

    func testSteeringWalksABodyToThePointAndSendsArrive() throws {
        let (v, p) = try game(walker)
        p.perform("p2d.steer", [.string("cow"), .int(300), .int(100), .int(120)])
        XCTAssertEqual(p.usage.steering, 1)
        run(p, seconds: 1)
        let mid = sample(p, "cow")
        XCTAssertGreaterThan(mid.x, 60)
        let v1 = sample(p, "cow", velocity: true)
        XCTAssertLessThanOrEqual(Double(hypot(v1.x, v1.y)), 121, "speed stays under the cap")
        run(p, seconds: 4)
        let end = sample(p, "cow")
        XCTAssertEqual(Double(end.x), 300, accuracy: 2)
        XCTAssertEqual(Double(end.y), 100, accuracy: 2)
        XCTAssertEqual(p.usage.steering, 0)
        v.updateNow()
        XCTAssertEqual(v.runtime.value(of: "arrived"), .string("cow"))
        XCTAssertEqual(p.usage.left, 0)
        p.perform("p2d.steer", [.string("cow"), .int(100), .null, .int(80)])
        run(p, seconds: 0.5)
        XCTAssertEqual(p.usage.left, 1, "a body steered left faces left")
        p.perform("p2d.steer", [.string("cow"), .int(100), .null, .int(0)])
        XCTAssertEqual(p.usage.steering, 0, "speed 0 stops steering")
    }

    func testSteeringWalksAKinematicBodyToThePointAndSendsArrive() throws {
        let (v, p) = try game("""
        import p2d
        state arrived = ""
        on arrive(id) { arrived = id }
        Physics(continuous: true, gravity: [0, 0], bounds: true) {
            Rect().frame(width: 20, height: 20).offset(x: 40, y: 190).body(.kinematic).id("lift")
        }.frame(width: 400, height: 400)
        """)
        p.perform("p2d.steer", [.string("lift"), .int(300), .int(100), .int(120)])
        XCTAssertEqual(p.usage.steering, 1)
        run(p, seconds: 1)
        let mid = sample(p, "lift")
        XCTAssertGreaterThan(mid.x, 60)
        run(p, seconds: 4)
        let end = sample(p, "lift")
        XCTAssertEqual(Double(end.x), 300, accuracy: 2)
        XCTAssertEqual(Double(end.y), 100, accuracy: 2)
        XCTAssertEqual(p.usage.steering, 0)
        v.updateNow()
        XCTAssertEqual(v.runtime.value(of: "arrived"), .string("lift"))
    }

    func testALaterMotionCancelsAGlideOrSteer() throws {
        let (v, p) = try game("""
        import p2d
        state arrived = ""
        on arrive(id) { arrived = id }
        Physics(continuous: true, gravity: [0, 0], bounds: true) {
            Rect().frame(width: 20, height: 20).offset(x: 40, y: 190).body(.kinematic).id("lift")
        }.frame(width: 400, height: 400)
        """)
        func position() -> SIMD2<Float> { sample(p, "lift") }
        p.perform("p2d.glide", [.string("lift"), .int(300), .int(100), .int(2)])
        run(p, seconds: 0.5)
        p.perform("p2d.velocity", [.string("lift"), .int(0), .int(0)])
        let stopped = position()
        run(p, seconds: 3)
        XCTAssertEqual(position(), stopped)
        XCTAssertEqual(p.usage.gliding, 0)
        v.updateNow()
        XCTAssertEqual(v.runtime.value(of: "arrived"), .string(""))
        p.perform("p2d.glide", [.string("lift"), .int(300), .int(100), .int(2)])
        p.perform("p2d.steer", [.string("lift"), .int(100), .int(300), .int(200)])
        XCTAssertEqual(p.usage.gliding, 0)
        p.perform("p2d.glide", [.string("lift"), .int(200), .int(200), .int(1)])
        XCTAssertEqual(p.usage.steering, 0)
        run(p, seconds: 3)
        XCTAssertEqual(Double(position().x), 200, accuracy: 2)
        XCTAssertEqual(Double(position().y), 200, accuracy: 2)
    }

    func testSeveralContainersRunSeparateWorldsUnderOneBodyCap() throws {
        let (v, p) = try game("""
        import p2d
        state a = range(200)
        state b = range(200)
        VStack {
            Physics(gravity: [0, 600]) {
                for i in a key i { Rect().frame(width: 2, height: 2).offset(x: (i % 100) * 3, y: (i / 100) * 3).body(.dynamic).id("a\\(i)") }
            }.frame(width: 400, height: 200).id("effects")
            Physics(continuous: true, gravity: [0, 0]) {
                Rect().frame(width: 10, height: 10).offset(x: 100, y: 100).body(.dynamic).id("hero")
                for i in b key i { Rect().frame(width: 2, height: 2).offset(x: (i % 100) * 3, y: 20 + (i / 100) * 3).body(.static).id("b\\(i)") }
            }.frame(width: 400, height: 200).id("farm")
        }
        """, budget: .plugin)
        XCTAssertEqual(p.usage.worlds - 1, 1)
        XCTAssertEqual(p.usage.worlds, 2)
        let total = p.usage.bodies
        XCTAssertEqual(total, LoomEffectBudget.plugin.bodies, "every container shares the document's body cap")
        XCTAssertNotNil(v.element(withId: "farm"))
        XCTAssertFalse(p.usage.games > 0, "a panel or side panel runs the continuous container one-shot")
        let hero = try XCTUnwrap(v.element(withId: "hero"))
        XCTAssertNotNil(p.transform(for: hero), "bodies of every world get their transforms")
        p.perform("p2d.velocity", [.string("hero"), .int(0), .int(0)])
        p.perform("p2d.place", [.string("hero"), .int(200), .int(150)])
        XCTAssertEqual(try XCTUnwrap(p.query("p2d.body", [.string("hero")]).asRecord?["x"]?.asDouble), 200, accuracy: 0.5, "an action naming a body reaches the world that holds it")
        p.perform("p2d.burst", [.int(100), .int(100), .int(20), .int(400), .list([]), .string("farm")])
        var farm = try XCTUnwrap(v.runtime.handle?.observe([.string("confetti"), .string("farm")]))
        XCTAssertEqual(farm.count(), 20)
        XCTAssertEqual(farm.count(), 20, "a burst naming a container goes there")
        var effects = try XCTUnwrap(v.runtime.handle?.observe([.string("confetti"), .string("effects")]))
        XCTAssertEqual(effects.count(), 20)
        XCTAssertEqual(effects.count(), 0)
        p.perform("p2d.burst", [.int(100), .int(100), .int(LoomEffectBudget.plugin.particles)])
        XCTAssertEqual(p.usage.particles, LoomEffectBudget.plugin.particles, "particles share one cap too")
        guard case let .record(hero) = p.query("p2d.body", [.string("hero")]) else { return XCTFail("p2d.body finds the hero in its world") }
        XCTAssertEqual(hero["x"]?.asDouble ?? 0, 200, accuracy: 0.5)
    }

    func testRemovingAContainerDropsItsWorld() throws {
        let (v, p) = try game("""
        import p2d
        state two = true
        VStack {
            Physics { Rect().frame(width: 10, height: 10).body(.dynamic).id("x") }.frame(width: 100, height: 100)
            if two { Physics { Rect().frame(width: 10, height: 10).body(.dynamic).id("y") }.frame(width: 100, height: 100) }
        }
        """)
        XCTAssertEqual(p.usage.worlds - 1, 1)
        v.runtime.set("two", .bool(false))
        v.updateNow()
        XCTAssertEqual(p.usage.worlds - 1, 0)
        XCTAssertEqual(p.usage.bodies, 1)
    }

    static let cowArt = """
    pixels cowArt(palette: ["w": "#ffffff", "k": "#222222"], size: [8, 4], data: \"\"\"
    wkkw wwww
    wwww wkkw
    kwwk kwwk
    .ww. .ww.
    \"\"\")
    spritesheet cow(image: "cowArt", frame: 4, clips: ["idle": ["frames": [0]], "walk": ["frames": [0, 1], "fps": 8]])
    """

    func testPluginSpritesTakeOnlyPixelsArtAndAreCapped() throws {
        let (_, atlas) = try game("""
        spritesheet hero(image: "hero.png", frame: 16, columns: 4, clips: ["idle": ["frames": [0]]])
        Physics(continuous: true) { Sprite("hero").frame(width: 16, height: 16) }.frame(width: 100, height: 100)
        """)
        XCTAssertEqual(atlas.usage.sprites, 0, "an image atlas is bytes from outside the document")
        let (_, crowd) = try game("""
        \(ContinuousPhysicsTests.cowArt)
        state herd = range(100)
        Physics(continuous: true, gravity: [0, 0]) {
            for i in herd key i { Sprite("cow").frame(width: 4, height: 4).offset(x: (i % 20) * 5, y: (i / 20) * 5) }
        }.frame(width: 400, height: 400)
        """)
        XCTAssertEqual(crowd.usage.sprites, LoomContinuousBudget.plugin.sprites)
    }
}
