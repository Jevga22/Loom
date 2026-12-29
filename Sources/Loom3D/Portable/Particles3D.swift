import LoomBridge
import CLoomBridge
import LoomCore
import LoomSIMD

@dynamicMemberLookup
struct ParticlesSpec3D: Equatable {
    var config: LoomParticleConfig

    static func == (lhs: Self, rhs: Self) -> Bool {
        loom_particle_equal(lhs.config, rhs.config)
    }

    subscript<T: Numeric>(dynamicMember key: WritableKeyPath<LoomParticleConfig, T>) -> T {
        get { config[keyPath: key] }
        set { config[keyPath: key] = newValue }
    }

    subscript(dynamicMember key: WritableKeyPath<LoomParticleConfig, Bool>) -> Bool {
        get { config[keyPath: key] }
        set { config[keyPath: key] = newValue }
    }

    subscript(dynamicMember key: WritableKeyPath<LoomParticleConfig, LoomRigVector>) -> F3 {
        get { config[keyPath: key].vector }
        set { config[keyPath: key] = .init(newValue) }
    }

    subscript(dynamicMember key: WritableKeyPath<LoomParticleConfig, (Float, Float)>) -> SIMD2<Float> {
        get { SIMD2(config[keyPath: key].0, config[keyPath: key].1) }
        set { config[keyPath: key] = (newValue.x, newValue.y) }
    }

    subscript(dynamicMember key: WritableKeyPath<LoomParticleConfig, LoomParticleLetters>) -> [UInt8] {
        get { config[keyPath: key].bytes }
        set { config[keyPath: key] = LoomParticleLetters(packed: loom_particle_codes(newValue, newValue.count), count: newValue.count) }
    }

    static let maxCount = 20000
    static let maxSystems = 48
    static let maxCandidates = 256

    static func budget(_ trust: LoomTrust) -> Int {
        loom_particle_budget(trust.rawValue)
    }

    init(_ value: Value?, codes: GlyphCodes3D = .ascii) {
        guard let value, case .record = value else {
            config = loom_particle_default()
            return
        }
        let bytes = LoomRustPacket(value).bytes
        let p = loom_particle_settings(bytes, bytes.count, codes.scalars, codes.scalars.count, codes.extended)
        config = p.config
        codes.extend(p.glyphs)
    }

    var hasSplashes: Bool { config.collide && config.splashCount > 0 }

    func bounds(centre: F3, windSpeed: Float) -> (lo: F3, hi: F3) {
        if config.followCamera { return (centre - F3(repeating: 1000), centre + F3(repeating: 1000)) }
        let speed = max(simd_length(config.velocityLow.vector), simd_length(config.velocityHigh.vector)) + windSpeed * config.wind
        let reach = min(1000, speed * config.life.1 + 0.5 * simd_length(config.gravity.vector) * config.life.1 * config.life.1 + config.wander * config.life.1 + max(config.size.0, config.size.1))
        let half = config.area.vector * 0.5 + F3(repeating: reach)
        return (centre - half, centre + half)
    }
}

private extension LoomParticleLetters {
    var bytes: [UInt8] { (try? loom_particle_letters(packed, count).bytes()) ?? [] }
}

struct ParticlesGPU {
    var box = F4.zero
    var boxSize = F4.zero
    var velocityLow = F4.zero
    var velocityHigh = F4.zero
    var accel = F4.zero
    var life = F4.zero
    var size = F4.zero
    var colorStart = F4.zero
    var colorEnd = F4.zero
    var spin = F4.zero
    var grid = F4.zero
    var wind = F4.zero
    var codes = SIMD4<UInt32>(repeating: 0)
    var splashCodes = SIMD4<UInt32>(repeating: 0)
    var counts = SIMD4<UInt32>(repeating: 0)

    static func pack(_ bytes: [UInt8]) -> SIMD4<UInt32> {
        let w = loom_particle_codes(bytes, bytes.count).words
        return SIMD4(w.0, w.1, w.2, w.3)
    }

    init() {}

    init(_ p: ParticlesSpec3D, count: Int, centre: F3, windVelocity: F3, heights: ParticleHeights3D?) {
        let square = heights?.square ?? LoomParticleSquare(x: 0, z: 0, cell: 1)
        loom_particle_prepare(p.config, count, .init(centre), .init(windVelocity), square, heights != nil, &self, MemoryLayout<Self>.stride)
    }
}

final class ParticleHeights3D {
    static let side = 48
    fileprivate var square = LoomParticleSquare(x: 0, z: 0, cell: 1)
    var origin: SIMD2<Float> { SIMD2(square.x, square.z) }
    var cell: Float { square.cell }
    private var last = LoomRigVector()
    private var previous = Double.nan
    private(set) var heights = [Float](repeating: 0, count: side * side)

    func update(scene: Scene3DModel, center: SIMD2<Float>, extent: Float) -> Bool {
        let size = loom_particle_cell(square, center.x, center.y, extent, scene.time, last, previous)
        guard size > 0, rebuild(scene: scene, center: center, cell: size) else { return false }
        last = LoomRigVector(x: center.x, y: 0, z: center.y)
        previous = scene.time
        return true
    }

    @discardableResult
    func rebuild(scene: Scene3DModel, center: SIMD2<Float>, cell: Float) -> Bool {
        let next = loom_particle_square(center.x, center.y, cell)
        guard next.cell > 0 else { return false }
        let terrain = scene.terrainNode(nil)
        let grid = terrain?.terrain?.grid
        let samples = grid?.samples?.heights ?? []
        var obstacles: [Float] = []
        for n in scene.nodes where n.hasBounds && n.shown && n.castShadow && (n.kind == .mesh || n.kind == .model || n.kind == .voxels) {
            if n.parent >= 0, scene.nodes[n.parent].kind == .terrain { continue }
            obstacles.append(contentsOf: [n.lo.x, n.lo.y, n.lo.z, n.hi.x, n.hi.y, n.hi.z])
        }
        let length = heights.count
        var output = [Float](repeating: 0, count: length)
        let status = loom_particle_project(next, grid?.bridgeGrid ?? .init(), samples, samples.count,
                                           LoomRigMatrix(terrain?.terrainMatrix ?? M3D.identity), obstacles, obstacles.count, &output, length)
        guard status == LOOM_BRIDGE_DONE else { return false }
        square = next
        heights = output
        previous = .nan
        return true
    }

    func height(_ x: Float, _ z: Float) -> Float {
        loom_particle_elevation(square, heights, heights.count, x, z)
    }
}
