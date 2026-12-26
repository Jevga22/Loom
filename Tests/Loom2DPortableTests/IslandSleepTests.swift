import XCTest
@testable import Loom2D

final class IslandSleepTests: XCTestCase {
    private func box(_ world: P2World, _ x: Float, _ y: Float, _ type: P2BodyType = .dynamic) -> Int32 {
        let body = world.createBody(P2BodyDef(type: type, position: V2(x, y)))
        world.addShape(body, .box(1, 1))
        return body
    }

    private func ground(_ world: P2World) {
        world.addShape(world.createBody(P2BodyDef(type: .static, position: V2(0, -0.5))), .box(200, 1))
    }

    private func touchingPairs(_ world: P2World) -> [(Int32, Int32)] {
        var pairs: [(Int32, Int32)] = []
        for i in 0..<world.contacts.count {
            let contact = world.contacts[i]
            if contact.flags & (ContactFlags.touching | ContactFlags.sensor) == ContactFlags.touching { pairs.append((contact.bodyA, contact.bodyB)) }
        }
        return pairs
    }

    private func islands(_ world: P2World, _ pairs: [(Int32, Int32)]) -> [[Int32]] {
        let dynamic = (0..<Int32(world.sims.count)).filter { world.isValid($0) && world.sims[$0].type == .dynamic }
        var neighbours: [Int32: [Int32]] = [:]
        for (a, b) in pairs where dynamic.contains(a) && dynamic.contains(b) {
            neighbours[a, default: []].append(b)
            neighbours[b, default: []].append(a)
        }
        var seen = Set<Int32>()
        return dynamic.compactMap { first in
            guard seen.insert(first).inserted else { return nil }
            var island = [first], next = 0
            while next < island.count {
                island += (neighbours[island[next]] ?? []).filter { seen.insert($0).inserted }
                next += 1
            }
            return island
        }
    }

    private func expectedAwake(_ world: P2World) -> Set<Int32> {
        var pairs = touchingPairs(world)
        var timers = (0..<world.sims.count).map { world.sims[$0].sleepTime }
        for (a, b) in pairs {
            if world.sims[a].type == .kinematic, world.linearVelocity(a) != .zero { timers[Int(b)] = 0 }
            if world.sims[b].type == .kinematic, world.linearVelocity(b) != .zero { timers[Int(a)] = 0 }
        }
        for i in 0..<world.joints.count where world.joints[i].alive {
            pairs.append((world.joints[i].bodyA, world.joints[i].bodyB))
            if world.joints[i].type == .motor { timers[Int(world.joints[i].bodyB)] = 0 }
        }
        var awake = Set((0..<Int32(world.sims.count)).filter { world.sims[$0].type == .kinematic && world.isAwake($0) && timers[Int($0)] < 0.5 })
        for island in islands(world, pairs) {
            guard let least = island.filter({ world.isAwake($0) }).map({ timers[Int($0)] }).min(), least < 0.5 else { continue }
            awake.formUnion(island)
        }
        return awake
    }

    func testIslandsSleepAndWakeAsAWhole() {
        let world = P2World()
        world.def.enableSleep = false
        ground(world)
        var boxes: [Int32] = []
        for column in 0..<12 { for row in 0..<4 { boxes.append(box(world, Float(column) * 3 - 18, 0.5 + Float(row))) } }
        let lift = box(world, 24, 0.5, .kinematic)
        let rider = box(world, 24, 1.5)
        world.createJoint(P2JointDef(type: .distance, bodyA: boxes[3], bodyB: boxes[7]))
        let motor = world.createJoint(P2JointDef(type: .motor, bodyA: boxes[11], bodyB: boxes[15]))
        var fellAsleep = 0, wokenByNeighbour = 0
        for step in 0..<1200 {
            if step % 90 == 60 { world.wake(boxes[(step / 90 * 7) % boxes.count]) }
            if step == 200 { world.setLinearVelocity(lift, V2(0, 0.02)) }
            if step == 500 { world.setLinearVelocity(lift, .zero) }
            if step == 600 { world.destroyJoint(motor) }
            if step == 700 { world.destroyBody(boxes[20]) }
            if step == 800 { boxes.append(box(world, 0, 12)) }
            world.step(1 / 60)
            guard world.awake.count > 0 else { continue }
            let before = Set((0..<Int32(world.sims.count)).filter { world.isAwake($0) })
            let expected = expectedAwake(world)
            world.sleepIslands(1 / 60)
            let after = Set((0..<Int32(world.sims.count)).filter { world.isAwake($0) })
            XCTAssertEqual(after, expected, "step \(step)")
            XCTAssertEqual(world.awakeBodyCount, expected.count, "step \(step)")
            fellAsleep += before.subtracting(after).count
            wokenByNeighbour += after.subtracting(before).count
        }
        XCTAssertGreaterThan(fellAsleep, 50)
        XCTAssertGreaterThan(wokenByNeighbour, 10)
        XCTAssertFalse(world.isAwake(rider))
    }

    func testStepSkipsIslandsAtRest() {
        let world = P2World()
        ground(world)
        let resting = (0..<40).map { box(world, Float($0) * 2 - 40, 0.5) }
        for _ in 0..<120 { world.step(1 / 60) }
        XCTAssertTrue(world.isSleeping)
        let moving = box(world, 60, 0.5)
        world.step(1 / 60)
        for body in resting { world.islandParent[body] = -7 }
        world.setLinearVelocity(moving, V2(1, 0))
        world.step(1 / 60)
        XCTAssertEqual((0..<world.awake.count).map { world.awake[$0] }, [moving])
        XCTAssertEqual(world.solvedContacts.count, 1)
        XCTAssertTrue(resting.allSatisfy { world.islandParent[$0] == -7 && !world.isAwake($0) })
    }

    func testASlowMotorKeepsItsBodyAwake() {
        for type in [P2JointType.revolute, .wheel, .prismatic] {
            let world = P2World()
            world.gravity = .zero
            let frame = world.createBody(P2BodyDef(type: .static))
            let driven = box(world, 0, 0)
            var definition = P2JointDef(type: type, bodyA: frame, bodyB: driven)
            definition.enableMotor = true
            definition.motorSpeed = 0.02
            definition.maxMotorTorque = 100
            let joint = world.createJoint(definition)
            for _ in 0..<300 { world.step(1 / 60) }
            XCTAssertEqual(type == .prismatic ? world.position(driven).x : world.angle(driven), 0.1, accuracy: 0.002, "\(type)")
            XCTAssertTrue(world.isAwake(driven), "\(type)")
            world.setMotorSpeed(joint, 0)
            for _ in 0..<60 { world.step(1 / 60) }
            XCTAssertFalse(world.isAwake(driven), "\(type)")
        }
    }
}
