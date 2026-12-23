import XCTest
@testable import LoomGame

final class PlatformerSweepTests: XCTestCase {
    private func fly<W: LoomPlatformerWorld>(_ velocity: SIMD2<Float>, through world: W, drop: Float = 0, skin: Float = 0.01) -> LoomPlatformerState {
        var state = LoomPlatformerState(position: .zero)
        state.velocity = velocity
        state.rising = velocity.y < 0
        state.drop = drop
        var tuning = LoomPlatformerTuning()
        tuning.airAcceleration = 0
        tuning.skin = skin
        LoomPlatformer.step(&state, input: .init(), tuning: tuning, gravity: 0, halfSize: SIMD2(0.1, 0.1), dt: 0.1, world: world)
        return state
    }

    func testDiagonalLandingUsesTheCrossedPlatformNotTheEndColumn() {
        for oneWay in [false, true] {
            let world = BoxWorld(boxes: [
                .init(lo: SIMD2(0.6, 1), hi: SIMD2(1.2, 1.1), oneWay: oneWay),
                .init(lo: SIMD2(1.5, 1.8), hi: SIMD2(3, 2))
            ])
            let state = fly(SIMD2(20, 20), through: world)
            XCTAssertEqual(state.position.x, 2, accuracy: 0.011)
            XCTAssertEqual(state.position.y, 0.9, accuracy: 0.011)
            XCTAssertFalse(state.grounded)
            XCTAssertFalse(state.landed)
            XCTAssertEqual(state.velocity, SIMD2(20, 0))
            XCTAssertEqual(state.groundBody, -1)
        }
    }

    func testDiagonalJumpHitsSuspendedCeilingButPassesThroughOneWay() {
        var world = BoxWorld(boxes: [.init(lo: SIMD2(0.6, -1.1), hi: SIMD2(1.2, -1))])
        let state = fly(SIMD2(20, -20), through: world)
        XCTAssertEqual(state.position.y, -0.9, accuracy: 0.011)
        XCTAssertEqual(state.position.x, 2, accuracy: 0.011)
        XCTAssertFalse(state.rising)
        XCTAssertEqual(state.velocity, SIMD2(20, 0))
        world.boxes[0].oneWay = true
        XCTAssertEqual(fly(SIMD2(20, -20), through: world).position, SIMD2(2, -2))
    }

    func testAirborneSweepDoesNotHitAnObstacleAboveTheTrajectory() {
        let world = BoxWorld(boxes: [.init(lo: SIMD2(1, -0.2), hi: SIMD2(1.1, 0.2))])
        let state = fly(SIMD2(20, 20), through: world)
        XCTAssertEqual(state.position, SIMD2(2, 2))
        XCTAssertEqual(state.wall, 0)
        XCTAssertEqual(state.velocity, SIMD2(20, 20))
    }

    func testWallSlideLandsOnMovingOneWayInTheSameTick() {
        let world = BoxWorld(boxes: [
            .init(lo: SIMD2(1, 0.6), hi: SIMD2(1.2, 2)),
            .init(lo: SIMD2(0, 1.6), hi: SIMD2(1, 1.7), oneWay: true, velocity: SIMD2(-2, 0))
        ])
        let state = fly(SIMD2(20, 20), through: world)
        XCTAssertEqual(state.wall, 1)
        XCTAssertEqual(state.position.x, 0.9, accuracy: 0.011)
        XCTAssertEqual(state.position.y, 1.5, accuracy: 0.011)
        XCTAssertEqual(state.velocity, .zero)
        XCTAssertTrue(state.landed)
        XCTAssertEqual(state.landingSpeed, 20)
        XCTAssertEqual(state.groundBody, 1)
        XCTAssertTrue(state.groundOneWay)
        XCTAssertEqual(state.groundVelocity, SIMD2(-2, 0))
        XCTAssertEqual(state.mode, .idle)
        let dropping = fly(SIMD2(20, 20), through: world, drop: 0.2)
        XCTAssertFalse(dropping.grounded)
        XCTAssertEqual(dropping.wall, 1)
        XCTAssertEqual(dropping.position.y, 2, accuracy: 0.011)
    }

    func testFloorThenWallKeepsFirstImpactSpeed() {
        let world = BoxWorld(boxes: [
            .init(lo: SIMD2(0, 1), hi: SIMD2(3, 2)),
            .init(lo: SIMD2(1.6, 0.6), hi: SIMD2(2, 1))
        ])
        let state = fly(SIMD2(20, 20), through: world)
        XCTAssertEqual(state.position.x, 1.5, accuracy: 0.011)
        XCTAssertEqual(state.position.y, 0.9, accuracy: 0.011)
        XCTAssertEqual(state.wall, 1)
        XCTAssertTrue(state.landed)
        XCTAssertEqual(state.landingSpeed, 20)
        XCTAssertEqual(state.velocity, .zero)
    }

    func testGlancingImpactsKeepNormalClearanceAndTangentialTravel() {
        let floor = BoxWorld(boxes: [.init(lo: SIMD2(-1, 0.2), hi: SIMD2(3, 1))])
        let landing = fly(SIMD2(20, 2), through: floor)
        XCTAssertEqual(landing.position.x, 2, accuracy: 0.0001)
        XCTAssertEqual(landing.position.y, 0.09, accuracy: 0.0001)
        XCTAssertTrue(landing.grounded)
        XCTAssertEqual(landing.landingSpeed, 2)

        let wall = BoxWorld(boxes: [.init(lo: SIMD2(-1, -1), hi: SIMD2(-0.2, 3))])
        let slide = fly(SIMD2(-2, 20), through: wall)
        XCTAssertEqual(slide.position.x, -0.09, accuracy: 0.0001)
        XCTAssertEqual(slide.position.y, 2, accuracy: 0.0001)
        XCTAssertEqual(slide.velocity, SIMD2(0, 20))
        XCTAssertEqual(slide.wall, -1)
    }

    func testZeroSkinStillDetectsSupportAtTheEndOfTheSweep() {
        let floor = BoxWorld(boxes: [.init(lo: SIMD2(-1, 1.1), hi: SIMD2(3, 2))])
        let state = fly(SIMD2(10, 10), through: floor, skin: 0)
        XCTAssertTrue(state.landed)
        XCTAssertEqual(state.position, SIMD2(1, 1))
        XCTAssertEqual(state.groundBody, 0)
        XCTAssertEqual(state.landingSpeed, 10)
    }

    private struct Ramp: LoomPlatformerWorld {
        let normal: SIMD2<Float>

        func cast(halfSize: SIMD2<Float>, from: SIMD2<Float>, by d: SIMD2<Float>, oneWay: Bool) -> LoomCastHit? {
            let approach = -(normal.x * d.x + normal.y * d.y)
            guard approach > 1e-6 else { return nil }
            let corner = from + halfSize
            let distance = 1.4 + normal.x * corner.x + normal.y * corner.y
            guard distance >= 0, distance <= approach else { return nil }
            return LoomCastHit(fraction: distance / approach, normal: normal, body: 7)
        }
    }

    func testDiagonalRampContactKeepsWalkableSupport() {
        let ramp = Ramp(normal: SIMD2(-0.6, -0.8))
        let state = fly(SIMD2(15, 20), through: ramp)
        XCTAssertTrue(state.landed)
        XCTAssertEqual(state.groundNormal, ramp.normal)
        XCTAssertEqual(state.groundBody, 7)
        XCTAssertEqual(state.landingSpeed, 20)
        XCTAssertEqual(state.velocity, SIMD2(15, 0))
        XCTAssertGreaterThan(state.position.x, 0.9)
        XCTAssertEqual(0.6 * state.position.x + 0.8 * state.position.y, 1.26, accuracy: 0.011)
    }

    private struct RampOnFloor: LoomPlatformerWorld {
        let ramp: Ramp
        let floor: BoxWorld

        func cast(halfSize: SIMD2<Float>, from: SIMD2<Float>, by d: SIMD2<Float>, oneWay: Bool) -> LoomCastHit? {
            let hits = [ramp.cast(halfSize: halfSize, from: from, by: d, oneWay: oneWay), floor.cast(halfSize: halfSize, from: from, by: d, oneWay: oneWay)]
            return hits.compactMap { $0 }.min { $0.fraction < $1.fraction }
        }
    }

    func testWalkingOntoASteepRampKeepsTheGroundWithoutSnapping() {
        let angle = Float(49) * .pi / 180
        let world = RampOnFloor(ramp: Ramp(normal: SIMD2(-sin(angle), -cos(angle))), floor: BoxWorld(boxes: [.init(lo: SIMD2(-9, 1), hi: SIMD2(9, 2))]))
        var tuning = LoomPlatformerTuning()
        tuning.snap = 0
        for speed: Float in [1, 2, 3, 4, 5, 6] {
            tuning.speed = speed
            var state = LoomPlatformerState(position: SIMD2(0, 0.8))
            var landings = 0
            for _ in 0..<240 {
                LoomPlatformer.step(&state, input: .init(move: 1), tuning: tuning, gravity: 30, halfSize: SIMD2(0.1, 0.1), dt: 1 / 120, world: world)
                if state.landed { landings += 1 }
            }
            XCTAssertEqual(landings, 1, "speed \(speed)")
            XCTAssertLessThan(state.position.y, 0.5, "speed \(speed)")
        }
    }

    func testSteepImpactProjectsVelocityAndRemainingTravel() {
        let ramp = Ramp(normal: SIMD2(-0.8, -0.6))
        let state = fly(SIMD2(10, 20), through: ramp)
        XCTAssertFalse(state.grounded)
        XCTAssertEqual(state.velocity.x, -6, accuracy: 0.001)
        XCTAssertEqual(state.velocity.y, 8, accuracy: 0.001)
        XCTAssertEqual(state.position.x, 0.408, accuracy: 0.011)
        XCTAssertEqual(state.position.y, 1.556, accuracy: 0.011)
    }
}
