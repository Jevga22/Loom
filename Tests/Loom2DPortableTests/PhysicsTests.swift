import XCTest
@testable import Loom2D

final class PhysicsTests: XCTestCase {
    func ground(_ w: P2World, y: Float = 0, width: Float = 40) -> Int32 {
        let g = w.createBody(P2BodyDef(type: .static, position: V2(0, y)))
        w.addShape(g, .box(halfWidth: width / 2, halfHeight: 0.5, center: V2(0, -0.5), angle: 0, radius: 0))
        return g
    }

    func pyramid(_ w: P2World, rows: Int, size: Float = 1) -> [Int32] {
        var ids: [Int32] = []
        let h = size / 2
        for row in 0..<rows {
            let count = rows - row
            for i in 0..<count {
                let x = (Float(i) - Float(count - 1) / 2) * size * 1.05
                let y = h + Float(row) * size
                let b = w.createBody(P2BodyDef(type: .dynamic, position: V2(x, y)))
                w.addShape(b, .box(halfWidth: h, halfHeight: h, center: .zero, angle: 0, radius: 0))
                ids.append(b)
            }
        }
        return ids
    }

    #if canImport(Darwin)
    func testNoAllocationsPerStep() {
        let w = P2World()
        _ = ground(w, width: 80)
        _ = pyramid(w, rows: 10)
        for _ in 0..<5 { w.step(1 / 60.0) }
        var before = malloc_statistics_t()
        malloc_zone_statistics(nil, &before)
        for _ in 0..<60 { w.step(1 / 60.0) }
        var after = malloc_statistics_t()
        malloc_zone_statistics(nil, &after)
        XCTAssertLessThanOrEqual(Int(after.blocks_in_use) - Int(before.blocks_in_use), 0)
    }
    #endif

    func testManyImpulsesInOneAnswerEqualTheSingleOnes() {
        let w = P2World()
        let floor = w.createBody(P2BodyDef(type: .static))
        w.addShape(floor, .box(20, 1))
        let balls = (0..<6).map { w.createBody(P2BodyDef(position: V2(Float($0) * 1.5, 2))) }
        for ball in balls { w.addShape(ball, .circle(0.5)) }
        let joints = zip(balls, balls.dropFirst()).map { w.createJoint(P2JointDef(type: .distance, bodyA: $0, bodyB: $1)) }
        while w.contactBeginEvents.isEmpty && w.stepCount < 120 { w.step(1 / 60) }
        w.destroyJoint(joints[2])
        let asked = joints + [-1, 99]
        XCTAssertEqual(w.jointImpulses(asked), asked.map(w.jointImpulse))
        XCTAssertGreaterThan(w.jointImpulses(joints).max() ?? 0, 0)
        let begun = w.contactBeginEvents
        XCTAssertGreaterThan(w.contactImpulses(begun).max() ?? 0, 0)
        XCTAssertEqual(w.contactImpulses(begun), begun.map(w.contactImpulse))
        XCTAssertEqual(w.jointImpulses([]), [])
    }

}
