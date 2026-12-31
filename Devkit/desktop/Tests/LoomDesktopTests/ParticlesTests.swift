@testable import LoomDesktop
@testable import LoomRenderer
import CLoomHost
import LoomCompiler
import LoomCore
import XCTest

final class ParticlesTests: XCTestCase {
    private let size = CGSize(width: 100, height: 100)

    override func setUp() { loom_panel_begin(100, 100) }
    override func tearDown() { _ = loom_panel_end(0, 0) }

    private func open(_ arguments: String, trust: LoomTrust = .app) throws -> Screen {
        try open(source: """
        state on = true
        on halt(v) { on = !v }
        VStack(spacing: 0) {
            Particles(playing: on, \(arguments)).frame(width: 100, height: 100)
        }
        """, trust: trust)
    }

    private func open(source: String, trust: LoomTrust = .app) throws -> Screen {
        let screen = try Screen(document: try LoomCompiler.compile(source), title: "", size: size, state: [:], trust: trust)
        screen.painter.isActive = { true }
        screen.frame(size, scale: 1, time: 0)
        return screen
    }

    @discardableResult
    private func step(_ screen: Screen, _ time: Double) throws -> RustHostedPage.ParticleFrame {
        screen.frame(size, scale: 1, time: time)
        return try XCTUnwrap(screen.hostedPage?.particles())
    }

    private func particleWake(_ screen: Screen, burst: Bool = false) throws -> Double? {
        let page = try XCTUnwrap(screen.hostedPage)
        let wake = page.nextWake(includingParts: true)
        XCTAssertEqual(page.nextWake, burst ? wake : nil)
        return wake
    }

    private func paced(_ arguments: String, x: Int = 0) throws -> Double? {
        let screen = try open(source: "ZStack { Particles(\(arguments)).frame(width: 40, height: 40).offset(x: \(x), y: 0) }")
        screen.frame(size, scale: 1, time: 0.5)
        XCTAssertNil(screen.painter.wake)
        return try particleWake(screen)
    }

    func testSlowParticlesAskForFewerFramesThanFastOnes() throws {
        XCTAssertEqual(try paced("birthRate: 6, lifetime: 1.5, velocity: 0.1, scale: 0.05, scaleRange: 0.02"), 1.0 / 30)
        XCTAssertEqual(try paced("birthRate: 6, lifetime: 1.5, velocity: 60"), 1.0 / 60)
        XCTAssertEqual(try paced("birthRate: 6, lifetime: 1.5, velocity: 0, yAcceleration: 200"), 1.0 / 60)
        XCTAssertEqual(try paced("birthRate: 6, lifetime: 0.3, velocity: 0"), 1.0 / 60)
    }

    func testParticlesOutsideTheWindowAskForNoFrames() throws {
        XCTAssertNil(try paced("birthRate: 6, lifetime: 1.5, velocity: 0.1, scale: 0.05", x: 110))
    }

    func testParticlesThatFlyInFromOutsideKeepMoving() throws {
        XCTAssertEqual(try paced("birthRate: 6, lifetime: 20, velocity: 200, direction: 180", x: 110), 1.0 / 60)
        XCTAssertEqual(try paced("x: -2, birthRate: 6, lifetime: 1.5, velocity: 0.1, scale: 0.05", x: 110), 1.0 / 30)
    }

    func testABurstPausesInAnInactiveWindowAndResumesWithoutCatchingUp() throws {
        let options = "birthRate: 8, duration: 0.5, lifetime: 1, velocity: 20, spin: 90, alphaSpeed: -1"
        let screen = try open(options)
        let before = try step(screen, 0.25).sparks
        XCTAssertNotNil(screen.hostedPage?.nextWake)
        screen.painter.keyWindow = { false }
        screen.painter.isActive = { false }
        XCTAssertEqual(try step(screen, 2).sparks, before)
        XCTAssertNil(screen.painter.wake ?? screen.hostedPage?.nextWake)
        screen.painter.isActive = { true }
        XCTAssertEqual(try step(screen, 10).sparks, before)
        XCTAssertNotNil(screen.hostedPage?.nextWake)
        XCTAssertEqual(try step(screen, 10.25).sparks, try step(try open(options), 0.5).sparks)
        XCTAssertTrue(try step(screen, 12).sparks.isEmpty)
        XCTAssertNil(screen.painter.wake ?? screen.hostedPage?.nextWake)
    }
}
