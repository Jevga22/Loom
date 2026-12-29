import CLoomBridge
import LoomBridge
import LoomSIMD

struct ParticleCard3D {
    var centre: F3
    var across: F3
    var along: F3
    var color: F3
    var code: UInt8
    var isNarrow: Bool
}

final class ParticleFlight3D {
    static let narrowShare: Float = 0.35
    private var view = LoomParticleView()
    private var systems: [ParticlesGPU] = []
    private var cards: [LoomParticleCard] = []

    var bytes: Int {
        systems.capacity * MemoryLayout<ParticlesGPU>.stride + cards.capacity * MemoryLayout<LoomParticleCard>.stride
    }

    func begin(time: Double, eye: F3, right: F3, up: F3) {
        view = LoomParticleView(time: time, eye: .init(eye), right: .init(right), up: .init(up))
        systems.removeAll(keepingCapacity: true)
    }

    func append(_ system: ParticlesGPU) {
        if system.counts.y > 0 && systems.count < ParticlesSpec3D.maxSystems { systems.append(system) }
    }

    func forEachCard(heights: ParticleHeights3D?, _ body: (ParticleCard3D, _ isLit: Bool) -> Void) {
        guard !systems.isEmpty else { return }
        let samples = heights?.heights ?? []
        let answer = loom_particle_flight(view, systems, systems.count, MemoryLayout<ParticlesGPU>.stride, samples, samples.count)
        guard let frame = try? LoomBridgeObject(answer), answer.length <= ParticlesSpec3D.maxCount * 4 else { return }
        if cards.count < answer.length { cards = Array(repeating: .init(), count: answer.length) }
        guard frame.use({ loom_particle_read($0, &cards, answer.length) }) == LOOM_BRIDGE_DONE else { return }
        for c in cards.prefix(answer.length) {
            body(ParticleCard3D(centre: c.centre.vector, across: c.across.vector, along: c.along.vector, color: c.color.vector,
                                code: c.code, isNarrow: c.narrow != 0), c.lit != 0)
        }
    }
}
