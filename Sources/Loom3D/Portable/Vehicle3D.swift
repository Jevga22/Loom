import CLoomBridge
import LoomBridge
import LoomSIMD
import LoomCore

struct P3Wheel {
    weak var node: Node3D?
    let mount: F3
    var drive: Bool
    var steer: Bool
}

struct P3Vehicle {
    let state: LoomBridgeObject
    var wheels: [P3Wheel] = []
}

extension ScenePhysics {
    static let vehicleBit: UInt32 = 0x0800_0000
    static let maxVehicles = 8
    static let maxWheels = 8

    func attachWheels(_ scene: Scene3DModel) {
        guard !vehicles.isEmpty || !wheelNodes.isEmpty else { return }
        wheelNodes.removeAll { $0.seen != generation || $0.bodySpec == .null }
        for (body, car) in vehicles {
            for index in car.wheels.indices.reversed() {
                if let node = car.wheels[index].node, node.seen == generation,
                   let id = node.bodySpec.asRecord?["vehicle"]?.asString, scene.node(id)?.body == body { continue }
                car.state.use { loom_vehicle_remove_wheel($0, index) }
                vehicles[body]?.wheels.remove(at: index)
            }
        }
        for n in wheelNodes {
            guard let spec = n.bodySpec.asRecord, let id = spec["vehicle"]?.asString,
                  let chassis = scene.node(id), let car = vehicles[chassis.body] else { continue }
            let index = car.wheels.firstIndex { $0.node === n } ?? car.wheels.count
            guard index < Self.maxWheels else { continue }
            let base = docPose(chassis), pose = docPose(n)
            let mount = index < car.wheels.count ? car.wheels[index].mount : simd_act(base.q.inverse, pose.p - base.p)
            let radius = max(0.02, min(limits.maxExtent, max(n.size.x, n.size.y, n.size.z) * 0.5))
            let drive = spec["drive"]?.isTruthy ?? true, steer = spec["steer"]?.isTruthy ?? (mount.z < 0)
            car.state.use { loom_vehicle_wheel($0, index, .init(mount), .init((base.q.inverse * pose.q).vector), radius, drive, steer) }
            let wheel = P3Wheel(node: n, mount: mount, drive: drive, steer: steer)
            if index < car.wheels.count {
                vehicles[chassis.body]?.wheels[index] = wheel
            } else {
                vehicles[chassis.body]?.wheels.append(wheel)
                n.driven = true
                n.bodyPos = pose.p
                n.bodyRot = pose.q
            }
        }
    }

    func driveVehicle(_ body: Int32, throttle: Float, steer: Float, brake: Float) {
        guard let car = vehicles[body] else { return }
        car.state.use { loom_vehicle_drive($0, throttle, steer, brake) }
        world.wake(body)
        kicked = true
    }

    func stepVehicles(_ h: Float) {
        world.modifyWorld { id in
            for body in vehicles.keys.sorted() {
                vehicles[body]?.state.use { loom_vehicle_step(id, $0, h) }
            }
        }
    }

    func drawWheels() {
        for (body, car) in vehicles {
            guard let chassis = owner(body) else { continue }
            for (index, wheel) in car.wheels.enumerated() {
                guard let node = wheel.node else { continue }
                let pose = car.state.use { loom_vehicle_placement($0, index, .init(chassis.bodyPos), .init(chassis.bodyRot.vector)) }
                node.bodyPos = pose.translation.vector
                node.bodyRot = simd_quatf(vector: pose.rotation.vector)
                node.driven = true
            }
        }
    }
}
