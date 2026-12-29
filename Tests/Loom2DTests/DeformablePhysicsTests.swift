import AppKit
import LoomCompiler
import LoomCore
import LoomDeformables
import LoomTools
import LoomUI
import simd
import XCTest
@testable import Loom2D

final class DeformablePhysicsTests: XCTestCase {
    private func makeView(_ source: String) throws -> LoomView {
        let doc = try LoomCompiler.compile(source)
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 440, height: 480), trust: .app)
        view.updateNow()
        return view
    }

    func testPressureKeepsAreaAndVolumeIncludingAfterDragging() {
        for is3D in [false, true] {
            var body = ParticleBody(kind: .soft, center: .zero, size: SIMD3(2, 1.7, 1.4), count: 32, is3D: is3D,
                                    compressibility: 0.3, minimumMeasure: 0.6, stiffness: 0.75)
            let rest = body.restMeasure
            XCTAssertGreaterThan(rest, 0)
            XCTAssertNotNil(body.beginGrab(at: SIMD3(1, 0, 0)))
            for i in 0..<180 {
                body.updateGrab(SIMD3(1, Float(i) * 0.003, 0))
                body.step(gravity: .zero)
                XCTAssertGreaterThan(body.measure / rest, 0.65)
                XCTAssertLessThan(body.measure / rest, 1.35)
            }
            body.updateGrab(nil)
            for _ in 0..<720 { body.step(gravity: .zero) }
            XCTAssertEqual(body.measure / rest, 1, accuracy: 0.08)
            XCTAssertTrue(body.sleeping)
        }
    }

    func testRopeChainAndClothTearAndStayFinite() {
        for kind: ParticleKind in [.rope, .chain, .cloth] {
            var body = ParticleBody(kind: kind, center: .zero, size: SIMD3(2, 2, 1), count: 25,
                                    tearRatio: 1.4, pinned: true)
            let first = body.positions[0]
            XCTAssertNotNil(body.beginGrab(at: body.positions[body.positions.count - 1]))
            body.updateGrab(SIMD3(6, 7, 0))
            for _ in 0..<90 { body.step(gravity: SIMD3(0, 2, 0)) }
            XCTAssertTrue(body.edges.contains { !$0.intact })
            XCTAssertEqual(body.positions[0], first)
            XCTAssertTrue(body.positions.allSatisfy { $0.x.isFinite && $0.y.isFinite && $0.z.isFinite })
            if kind == .cloth { XCTAssertLessThan(body.activeTriangles.count, body.triangles.count) }
        }
    }

    func testEveryParticleKindIsDeterministicAndBounded() {
        for kind: ParticleKind in [.soft, .rope, .chain, .cloth, .fluid, .particles] {
            func simulate(_ seed: UInt64, y: Float = 2) -> [SIMD3<Float>] {
                var body = ParticleBody(kind: kind, center: SIMD3(0, y, 0), size: SIMD3(2, 1, 1), count: 1000, seed: seed)
                for _ in 0..<120 {
                    body.stepBatch(substeps: 1, gravity: SIMD3(0, -3, 0), obstacles: [], surfaces: [],
                                   rectClamp: (-.infinity, 0, .infinity, .infinity))
                }
                XCTAssertLessThanOrEqual(body.positions.count, ParticleBody.maxParticles)
                XCTAssertLessThanOrEqual(body.edges.count, ParticleBody.maxEdges)
                XCTAssertTrue(body.positions.allSatisfy { $0.x.isFinite && $0.y >= 0 })
                return body.positions
            }
            let result = simulate(11)
            XCTAssertEqual(result, simulate(11))
            if kind == .fluid || kind == .particles { XCTAssertNotEqual(result, simulate(18)) }
            _ = simulate(11, y: 0.5)
        }
    }

    func testDocumentSensorsSleepWakeBreakQueriesAndOneWay() throws {
        Loom2D.install()
        let view = try makeView("""
        import p2d
        state entered = false
        state exited = false
        state sleeping = false
        state woke = false
        state broken = false
        state impulse = 0
        on physicsSensorEnter(id, other) { if id == "gate" && other == "ball" { entered = true } }
        on physicsSensorExit(id, other) { if id == "gate" && other == "ball" { exited = true } }
        on physicsSleep(id) { if id == "ball" { sleeping = true } }
        on physicsWake(id) { if id == "ball" { woke = true } }
        on physicsBreak(id, kind, amount) { if id == "fragile" && kind == "body" { broken = true } }
        on physicsContactImpulse(a, b, amount) { if a == "fragile" || b == "fragile" { impulse = amount } }
        Physics(gravity: [0, 750]) {
            Rect().frame(width: 100, height: 20).offset(x: 70, y: 102).body(.sensor).id("gate")
            Rect().frame(width: 100, height: 12).offset(x: 70, y: 185).body(.static, oneWay: true).id("platform")
            Circle().frame(width: 20, height: 20).offset(x: 110, y: 225).body(.dynamic, velocity: [0, -525]).id("ball")
            Rect().frame(width: 32, height: 32).offset(x: 230, y: 52).body(.breakable, breakImpulse: 0.005).id("fragile")
        }.frame(width: 340, height: 330)
        """)
        let plugin = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        for _ in 0..<240 { plugin.tick(1 / 60) }
        XCTAssertEqual(view.runtime.value(of: "entered"), .bool(true))
        XCTAssertEqual(view.runtime.value(of: "exited"), .bool(true))
        XCTAssertEqual(view.runtime.value(of: "sleeping"), .bool(true))
        XCTAssertEqual(view.runtime.value(of: "broken"), .bool(true))
        XCTAssertGreaterThan(view.runtime.value(of: "impulse")?.asDouble ?? 0, 0)
        guard case let .record(pose) = plugin.query("p2d.body", [.string("ball")]) else { return XCTFail("missing ball") }
        XCTAssertEqual(pose["y"]?.asDouble ?? 0, 175, accuracy: 1)
        XCTAssertEqual(plugin.query("p2d.regionQuery", [.int(95), .int(160), .int(128), .int(199)]),
                       .list([.string("ball"), .string("platform")]))
        plugin.perform("p2d.push", [.string("ball"), .int(0), .int(-100)])
        plugin.tick(1 / 30)
        XCTAssertEqual(view.runtime.value(of: "woke"), .bool(true))
    }

    func testRegionQueryFindsTheDrawnSoftBodyInBothDirections() throws {
        Loom2D.install()
        let view = try makeView("""
        Physics(gravity: [0, 0], bounds: false) {
            Circle().frame(width: 50, height: 50).offset(x: 80, y: 30).body(.soft).id("soft")
        }.frame(width: 180, height: 120)
        """)
        let plugin = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        plugin.tick(1 / 60)
        let frame = try XCTUnwrap(view.shapes().first?.path).boundingBox
        let x = Double(frame.midX), y = Double(frame.midY)
        XCTAssertEqual(plugin.query("p2d.regionQuery", [.double(x - 1), .double(y - 1), .double(x + 1), .double(y + 1)]), .list([.string("soft")]))
        XCTAssertEqual(plugin.query("p2d.regionQuery", [.double(x + 1), .double(y + 1), .double(x - 1), .double(y - 1)]), .list([.string("soft")]))
        XCTAssertEqual(plugin.query("p2d.regionQuery", [.int(-20), .int(-20), .int(-10), .int(-10)]), .list([]))
    }

    func testGearAndPulleyRatiosAreConstrained() throws {
        Loom2D.install()
        let view = try makeView("""
        Physics(gravity: [0, 0], bounds: false) {
            Circle().frame(width: 30, height: 30).offset(x: 30, y: 90).body(.dynamic).joint(kind: .revolute, motor: 90).id("a")
            Circle().frame(width: 30, height: 30).offset(x: 90, y: 90).body(.dynamic).joint(kind: .revolute).joint(to: "a", kind: .gear, ratio: 2).id("b")
            Circle().frame(width: 24, height: 24).offset(x: 172, y: 170).body(.dynamic, velocity: [0, 35]).id("c")
            Circle().frame(width: 24, height: 24).offset(x: 228, y: 190).body(.dynamic)
                .joint(to: "c", kind: .pulley, anchor: [184, 30], pulleyAnchor: [240, 30], ratio: 2).id("d")
        }.frame(width: 330, height: 350)
        """)
        let p = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        for _ in 0..<120 { p.tick(1 / 60) }
        let a = p.sample("a", "spin") * .pi / 180
        let b = p.sample("b", "spin") * .pi / 180
        XCTAssertGreaterThan(abs(a), 0.5)
        XCTAssertEqual(a + 2 * b, 0, accuracy: 0.1)
        let y = p.sample("c", "y") + 2 * p.sample("d", "y")
        XCTAssertEqual(y, 182 + 2 * 202, accuracy: 1)
    }

    func testGalleryPhysicsCompilesAndRecordsFrameCost() throws {
        Loom2D.install()
        let pages = GalleryFixtures.pages.filter { $0.section == "Loom2D" && $0.id.hasPrefix("physics-") }
        XCTAssertEqual(pages.count, 5)
        for page in pages {
            let view = try makeView(page.source)
            let plugin = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
            XCTAssertTrue(plugin.usage.bodies > 0, page.id)
            var times: [Double] = []
            for i in 0..<240 {
                if i % 45 == 0 { plugin.perform("p2d.wake", []) }
                let start = ProcessInfo.processInfo.systemUptime
                plugin.tick(1 / 60)
                if i >= 20 { times.append((ProcessInfo.processInfo.systemUptime - start) * 1000) }
            }
            times.sort()
            print("physics2-bench \(page.id) median=\(times[times.count / 2]) ms p95=\(times[209]) ms")
        }
    }

    func testDeformableLayerAndModelAreFreed() throws {
        Loom2D.install()
        weak var released: LoomPhysicsPlugin?
        weak var drawing: CALayer?
        try autoreleasepool {
            let view = try makeView("""
            Physics { Circle().frame(width: 50, height: 50).body(.soft).id("soft") }.frame(width: 180, height: 120)
            """)
            let plugin = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
            plugin.tick(1 / 60)
            released = plugin
            XCTAssertNotNil(plugin.query("p2d.body", [.string("soft")]).asRecord)
            let shape = try XCTUnwrap(view.shapes().first)
            drawing = shape
            XCTAssertNotNil(shape.path)
        }
        XCTAssertNil(released)
        CATransaction.flush()
        XCTAssertNil(drawing?.superlayer)
    }

    func testNewPhysicsLabelsAndMetadata() throws {
        let invalid = [
            "Physics(fields: [.updraft(strength: 1)]) { Rect() }",
            "Physics(fields: [.wind(power: 1)]) { Rect() }",
            "Physics { Rect().body(.soft, minVolume: 1) }",
            "Physics { Rect().body(.dynamic, material: .foam) }",
            "Scene3D(fields: [.drag(force: 2)]) { Mesh(.box) }",
            "Scene3D(gravity: [0, -10, 0]) { Mesh(.box).body3d(.fluid) }",
        ]
        for source in invalid { XCTAssertThrowsError(try LoomCompiler.compile(source), source) }
        let source = "Physics { Rect().body(.soft, compressibility: 2) }"
        let word = (source as NSString).range(of: "compressibility")
        let doc = LoomCompletion.documentation(source, at: word.location + 3, data: LoomCompletionData())?.doc
        XCTAssertTrue(doc?.summary.contains("Gas compliance") == true)
    }
}

extension DeformablePhysicsTests {
    func testSoftSurfaceSeparatesAnotherBody() throws {
        for is3D in [false, true] {
            let body = ParticleBody(kind: .soft, center: .zero, size: SIMD3(2, 2, 2), count: 24, is3D: is3D)
            let surface = try XCTUnwrap(ParticleSurface(body))
            let touching = SIMD3<Float>(0.97, 0, 0)
            let far = SIMD3<Float>(3, 0, 0)
            XCTAssertGreaterThan(surface.project(touching, radius: 0.1).x, touching.x)
            XCTAssertEqual(surface.project(far, radius: 0.1), far)
        }
    }

    func testMotorMouseAndBreakableJoint() throws {
        Loom2D.install()
        let view = try makeView("""
        state broken = ""
        on physicsBreak(id, type, amount) { if type == "joint" { broken = id } }
        Physics(gravity: [0, 0], bounds: false) {
            Rect().frame(width: 26, height: 26).offset(x: 34, y: 61).body(.dynamic, velocity: [60, 0])
                .joint(kind: .motor, hertz: 7, force: 100, torque: 10).id("servo")
            Circle().frame(width: 22, height: 22).offset(x: 125, y: 100).body(.dynamic)
                .joint(kind: .mouse, anchor: [136, 75], hertz: 6, damping: 0.8).id("mouse")
            Circle().frame(width: 18, height: 18).offset(x: 200, y: 138).body(.dynamic, velocity: [200, 0])
                .joint(kind: .spring, anchor: [209, 85], length: 25, hertz: 8, breakImpulse: 0.001).id("break")
        }.frame(width: 350, height: 300)
        """)
        let p = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        for _ in 0..<120 { p.tick(1 / 60) }
        XCTAssertEqual(p.sample("servo", "x"), 47, accuracy: 1)
        XCTAssertEqual(p.sample("mouse", "y"), 75, accuracy: 1)
        XCTAssertEqual(view.runtime.value(of: "broken"), .string("break"))
        XCTAssertEqual(p.usage.joints, 2)
    }

    func testDeformableSensorsEnterAndExitOnceAndRespectMasks() throws {
        Loom2D.install()
        let view = try makeView("""
        import p2d
        state crossings = []
        on physicsSensorEnter(sensor, id) { crossings = crossings + [sensor + ":" + id] }
        on physicsSensorExit(sensor, id) { crossings = crossings + ["left:" + id] }
        Physics(gravity: [0, 0], bounds: false) {
            Rect().frame(width: 56, height: 56).offset(x: 95, y: 74).body(.sensor, mask: 2).id("gate")
            Circle().frame(width: 30, height: 30).offset(x: 28, y: 86).body(.soft, category: 2, particles: 14).id("visitor")
            Circle().frame(width: 20, height: 20).offset(x: 110, y: 81).body(.soft, category: 4, particles: 12).id("ignored")
        }.frame(width: 330, height: 240)
        """)
        let p = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        p.perform("p2d.place", [.string("visitor"), .int(124), .int(101)])
        for _ in 0..<4 { p.tick(1 / 60) }
        p.perform("p2d.place", [.string("visitor"), .int(240), .int(101)])
        for _ in 0..<4 { p.tick(1 / 60) }
        XCTAssertEqual(view.runtime.value(of: "crossings"), .list([.string("gate:visitor"), .string("left:visitor")]))
    }

    func testDeformablesUseLayerNames() throws {
        Loom2D.install()
        let view = try makeView("""
        import p2d
        Physics(gravity: [0, 900], bounds: false, layers: ["jelly", "shelf", "floor"]) {
            Circle().frame(width: 40, height: 40).offset(x: 80, y: 20).body(.soft, layer: "jelly", collidesWith: ["floor"], particles: 16).id("blob")
            Rect().frame(width: 200, height: 20).offset(x: 0, y: 100).body(.static, layer: "shelf").id("shelf")
            Rect().frame(width: 200, height: 20).offset(x: 0, y: 220).body(.static, layer: "floor").id("floor")
        }.frame(width: 200, height: 300)
        """)
        let p = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        func hit(_ layer: String) -> Value? {
            guard case let .record(hit) = p.query("p2d.raycast", [.int(103), .int(0), .int(103), .int(300), .string(layer)]) else { return nil }
            return hit["id"]
        }
        XCTAssertEqual(hit("jelly"), .string("blob"))
        XCTAssertEqual(hit("floor"), .string("floor"))
        for _ in 0..<120 { p.tick(1 / 60) }
        let y = p.sample("blob", "y")
        XCTAssertGreaterThan(y, 140)
        XCTAssertLessThan(y, 221)
    }

    func testFieldsRespectRegionsAndCategories() throws {
        Loom2D.install()
        let view = try makeView("""
        import p2d
        Physics(gravity: [0, 180], bounds: false, fields: [
            .gravity(vector: [0, 0], mask: 2),
            .wind(center: [120, 70], size: [240, 140], vector: [200, 0], strength: 2, mask: 2)
        ]) {
            Circle().frame(width: 16, height: 16).offset(x: 12, y: 22).body(.dynamic, category: 2, gravityScale: 2).id("rigid")
            Circle().frame(width: 24, height: 24).offset(x: 58, y: 60).body(.soft, category: 2, particles: 14, gravityScale: 2).id("soft")
            Circle().frame(width: 12, height: 12).offset(x: 86, y: 12).body(.dynamic, category: 4).id("other")
        }.frame(width: 400, height: 300)
        """)
        let physics = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        let x = physics.sample("soft", "x"), y = physics.sample("soft", "y")
        for _ in 0..<24 { physics.tick(1 / 60) }
        XCTAssertGreaterThan(physics.sample("rigid", "vx"), 140)
        XCTAssertEqual(physics.sample("rigid", "vy"), 0)
        XCTAssertGreaterThan(physics.sample("soft", "x"), x + 10)
        XCTAssertEqual(physics.sample("soft", "y"), y, accuracy: 0.5)
        XCTAssertEqual(physics.sample("other", "vx"), 0)
        XCTAssertGreaterThan(physics.sample("other", "vy"), 60)
    }

    func testVortexSwirlsAroundItsAxisWithFalloff() {
        let gravity = SIMD3<Float>(0, 100, 0)
        let spatial = LoomPhysicsField.parse(.list([
            .record(["case": .string("vortex"), "center": .list([.int(0), .int(0), .int(0)]), "strength": .int(4), "vector": .list([.int(0), .int(2), .int(0)])])
        ]), dimensions: 3)
        let a = spatial[0].acceleration(at: SIMD3(3, 7, 0), velocity: .zero, gravity: gravity, category: 1)
        XCTAssertEqual(a.x, 0, accuracy: 1e-5)
        XCTAssertEqual(a.y, 0, accuracy: 1e-5)
        XCTAssertEqual(a.z, -4, accuracy: 1e-5)
    }

    func testShapeCastSweepsACircleToTheFirstBody() throws {
        Loom2D.install()
        let view = try makeView("""
        import p2d
        Physics(gravity: [0, 0], bounds: false) {
            Rect().frame(width: 200, height: 20).offset(x: 0, y: 200).body(.static).id("floor")
        }.frame(width: 300, height: 300)
        """)
        let plugin = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        plugin.tick(1 / 60)
        guard case let .record(hit) = plugin.query("p2d.shapeCast", [.int(10), .int(100), .int(0), .int(100), .int(300)]) else { return XCTFail("no hit") }
        XCTAssertEqual(hit["id"], .string("floor"))
        XCTAssertEqual(hit["y"]?.asDouble ?? 0, 190, accuracy: 1.5)
        XCTAssertEqual(plugin.query("p2d.shapeCast", [.int(10), .int(250), .int(0), .int(250), .int(300)]), .null)
        guard case let .record(ray) = plugin.query("p2d.raycast", [.int(100), .int(0), .int(100), .int(300)]) else { return XCTFail("no ray") }
        XCTAssertGreaterThan(ray["y"]?.asDouble ?? 0, hit["y"]?.asDouble ?? 0)
    }

    func testEventPairsFilterContactEventsByCategory() throws {
        Loom2D.install()
        let view = try makeView("""
        import p2d
        state hits = []
        state begins = []
        on collide(a, b, speed) { hits = hits + [a + b] }
        on physicsContactBegin(a, b, impulse) { begins = begins + [a + b] }
        Physics(gravity: [0, 900], bounds: false, eventPairs: [[2, 1]]) {
            Rect().frame(width: 300, height: 20).offset(x: 0, y: 200).body(.static).id("floor")
            Circle().frame(width: 20, height: 20).offset(x: 60, y: 120).body(.dynamic, category: 2).id("red")
            Circle().frame(width: 20, height: 20).offset(x: 200, y: 120).body(.dynamic, category: 4).id("blue")
        }.frame(width: 300, height: 300)
        """)
        let plugin = try XCTUnwrap(view.plugin(LoomPhysicsPlugin.self))
        for _ in 0..<90 { plugin.tick(1 / 60) }
        let hits = view.runtime.value(of: "hits")?.asList?.compactMap(\.asString) ?? []
        let begins = view.runtime.value(of: "begins")?.asList?.compactMap(\.asString) ?? []
        XCTAssertFalse(hits.isEmpty)
        XCTAssertTrue(hits.allSatisfy { $0.contains("red") })
        XCTAssertFalse(begins.isEmpty)
        XCTAssertTrue(begins.allSatisfy { !$0.contains("blue") })
    }
}
