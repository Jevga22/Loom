import LoomCompiler
import LoomCore
import LoomGeometry
@testable import LoomUI
import XCTest

final class TransformComposerTests: XCTestCase {
    private final class Layer {}

    private final class Host: LoomTransformHost {
        static var posed: LoomTransform3D?
        static var unposed: LoomTransform3D?

        static func localTransform(_ e: Element, _ s: ElementStyle, pose: Bool) -> LoomTransform3D? { pose ? posed : unposed }

        var shown: [String: LoomTransform3D] = [:]
        var tick: ((Double) -> Void)?
        var starts = 0
        var stops = 0

        func setTransform(_ transform: LoomTransform3D, of e: Element) { shown[e.style.id] = transform }

        func loomFrames(maxFps: Double, _ tick: @escaping (Double) -> Void) -> () -> Void {
            starts += 1
            self.tick = tick
            return { [weak self] in
                self?.stops += 1
                self?.tick = nil
            }
        }
    }

    private final class Plugin {
        var ownsPose = false
        var transform: LoomTransform3D?
        var hitTransform: LoomTransform3D?
        var contentTransform: CGAffineTransform?

        init(_ transform: LoomTransform3D? = nil, hit: LoomTransform3D? = nil, ownsPose: Bool = false) {
            self.transform = transform
            hitTransform = hit
            self.ownsPose = ownsPose
        }

        var source: LoomTransformSource {
            LoomTransformSource(plugin: self, ownsPose: { self.ownsPose }, transform: { _ in self.transform },
                                hitTransform: { _ in self.hitTransform }, contentTransform: { _ in self.contentTransform })
        }
    }

    private var now = 0.0
    private let host = Host()
    private let second = LoomCurve(kind: .timing("linear"), duration: 1, delay: 0)

    override func setUp() {
        super.setUp()
        LoomTransformComposer.now = { [unowned self] in now }
    }

    override func tearDown() {
        LoomTransformComposer.now = { LoomTraceClock.uptime() }
        Host.posed = nil
        Host.unposed = nil
        super.tearDown()
    }

    private func move(_ x: CGFloat) -> LoomTransform3D { LoomTransform3D.identity.translatedBy(x: x, y: 0, z: 0) }
    private func grow(_ scale: CGFloat) -> LoomTransform3D { LoomTransform3D.identity.scaledBy(x: scale, y: scale, z: 1) }

    private func composer(_ transformers: [Plugin] = [], hitters: [Plugin] = []) -> LoomTransformComposer {
        LoomTransformComposer(host: host, transformers: transformers.map(\.source), hitters: hitters.map(\.source))
    }

    private func session() throws -> LoomLayoutSession {
        let session = LoomLayoutSession(document: try LoomCompiler.compile("""
        ZStack { Rect().frame(width: 20, height: 10).id("box") }.frame(width: 200, height: 200)
        """), measurer: ZeroTextMeasurer())
        _ = session.layout(in: CGSize(width: 200, height: 200))
        return session
    }

    private func box(in session: LoomLayoutSession) throws -> Element {
        var match: Element?
        session.runtime.root.forEachDescendant { if $0.style.id == "box" { match = $0 } }
        return try XCTUnwrap(match)
    }

    private func assert(_ transform: LoomTransform3D?, scale: CGFloat, x: CGFloat, line: UInt = #line) throws {
        let transform = try XCTUnwrap(transform, line: line)
        XCTAssertEqual(transform.m11, scale, accuracy: 1e-12, line: line)
        XCTAssertEqual(transform.m41, x, accuracy: 1e-12, line: line)
    }

    func testPluginsApplyInOrderAfterTheElementsOwnTransform() throws {
        let session = try session(), box = try box(in: session)
        let mover = Plugin(move(10)), grower = Plugin(grow(2))
        try assert(composer([mover, grower]).transform(box, box.style, curve: nil), scale: 2, x: 20)
        try assert(composer([grower, mover]).transform(box, box.style, curve: nil), scale: 2, x: 10)
        Host.posed = move(3)
        try assert(composer([mover, grower]).transform(box, box.style, curve: nil), scale: 2, x: 26)
        grower.transform = nil
        try assert(composer([mover, grower]).transform(box, box.style, curve: nil), scale: 1, x: 13)
        XCTAssertNil(composer([grower]).transform(box, box.style, curve: nil))
    }

    func testAPluginThatOwnsThePoseReplacesTheElementsPose() throws {
        let session = try session(), box = try box(in: session)
        Host.posed = move(5)
        Host.unposed = grow(3)
        let body = Plugin(move(1))
        try assert(composer([body]).transform(box, box.style, curve: nil), scale: 1, x: 6)
        body.ownsPose = true
        try assert(composer([body, Plugin()]).transform(box, box.style, curve: nil), scale: 3, x: 1)
        try assert(composer([body]).transform(box, box.style, curve: second), scale: 3, x: 1)
    }

    func testAnInterruptedTweenContinuesFromTheTransformOnScreen() throws {
        let session = try session(), box = try box(in: session)
        let composer = composer([Plugin(.identity)])
        Host.posed = grow(1)
        try assert(composer.transform(box, box.style, curve: second), scale: 1, x: 0)
        XCTAssertEqual(host.starts, 0)
        Host.posed = grow(3)
        try assert(composer.transform(box, box.style, curve: second), scale: 1, x: 0)
        XCTAssertTrue(composer.hasTween(for: ObjectIdentifier(box)))
        now = 0.5
        try assert(composer.transform(box, box.style, curve: second), scale: 2, x: 0)
        Host.posed = grow(6)
        try assert(composer.transform(box, box.style, curve: second), scale: 2, x: 0)
        now = 1
        try assert(composer.transform(box, box.style, curve: second), scale: 4, x: 0)
        now = 1.5
        try assert(composer.transform(box, box.style, curve: second), scale: 6, x: 0)
        XCTAssertEqual(host.starts, 1)
    }

    func testFramesShowTheTweenAndStopAtItsEnd() throws {
        let session = try session(), box = try box(in: session)
        let composer = composer([Plugin(move(7))])
        _ = composer.transform(box, box.style, curve: second)
        Host.posed = grow(3)
        _ = composer.transform(box, box.style, curve: LoomCurve(kind: .timing("linear"), duration: 1, delay: 0.5))
        now = 1
        host.tick?(now)
        XCTAssertTrue(host.shown.isEmpty)
        box.renderObject = Layer()
        host.tick?(now)
        try assert(host.shown["box"], scale: 2, x: 7)
        XCTAssertEqual(composer.tweenCount, 1)
        XCTAssertEqual(host.stops, 0)
        now = 1.5
        host.tick?(now)
        try assert(host.shown["box"], scale: 3, x: 7)
        XCTAssertEqual(composer.tweenCount, 0)
        XCTAssertEqual(host.stops, 1)
        XCTAssertNil(host.tick)
    }

    func testATweenEndsWithItsElement() throws {
        let composer = composer([Plugin(.identity)])
        try { () throws -> Void in
            let session = try session(), box = try box(in: session)
            _ = composer.transform(box, box.style, curve: second)
            Host.posed = grow(3)
            _ = composer.transform(box, box.style, curve: second)
        }()
        XCTAssertEqual(composer.tweenCount, 1)
        now = 0.5
        host.tick?(now)
        XCTAssertEqual(composer.tweenCount, 0)
        XCTAssertEqual(host.stops, 1)
    }

    func testStoppingForgetsTheTweens() throws {
        let session = try session(), box = try box(in: session)
        let composer = composer([Plugin(.identity)])
        _ = composer.transform(box, box.style, curve: second)
        Host.posed = grow(3)
        _ = composer.transform(box, box.style, curve: second)
        composer.stop()
        XCTAssertEqual(host.stops, 1)
        XCTAssertEqual(composer.tweenCount, 0)
        Host.posed = grow(5)
        try assert(composer.transform(box, box.style, curve: second), scale: 5, x: 0)
        XCTAssertEqual(composer.tweenCount, 0)
    }

    func testAPluginMovesItsOwnPartAndKeepsTheOthers() throws {
        let session = try session(), box = try box(in: session)
        Host.posed = move(5)
        let body = Plugin(move(100), ownsPose: true), scene = Plugin(grow(2))
        try assert(composer([body]).compose(box, from: body, ownsPose: true, move(1)), scale: 1, x: 1)
        try assert(composer([body, scene]).compose(box, from: body, ownsPose: true, move(1)), scale: 2, x: 2)
        try assert(composer([scene]).compose(box, from: scene, ownsPose: false, grow(3)), scale: 3, x: 15)
        let tweening = composer([scene])
        _ = tweening.transform(box, box.style, curve: second)
        Host.posed = move(9)
        _ = tweening.transform(box, box.style, curve: second)
        now = 0.5
        try assert(tweening.compose(box, from: scene, ownsPose: false, .identity), scale: 1, x: 7)
    }

    func testHitsGoThroughTheSameTransforms() throws {
        let session = try session(), box = try box(in: session)
        Host.posed = move(5)
        Host.unposed = grow(3)
        let body = Plugin(hit: move(1)), scene = Plugin(hit: grow(2))
        try assert(composer(hitters: [body]).hitTransform(box), scale: 1, x: 6)
        try assert(composer(hitters: [body, scene]).hitTransform(box), scale: 2, x: 12)
        body.ownsPose = true
        try assert(composer(hitters: [body, scene]).hitTransform(box), scale: 6, x: 2)
        body.hitTransform = nil
        try assert(composer(hitters: [body, scene]).hitTransform(box), scale: 2, x: 10)
        scene.hitTransform = nil
        XCTAssertNil(composer(hitters: [body, scene]).hitTransform(box))
        XCTAssertNil(composer(hitters: [body, scene]).contentTransform(box))
        scene.contentTransform = CGAffineTransform(translationX: 4, y: 0)
        XCTAssertEqual(composer(hitters: [body, scene]).contentTransform(box), CGAffineTransform(translationX: 4, y: 0))
    }
}
