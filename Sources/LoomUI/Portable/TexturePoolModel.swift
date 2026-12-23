struct LoomTexturePoolModel<Texture> {
    private struct Idle {
        let texture: Texture
        let width: Int
        let height: Int
        var cost: Int { LoomTexturePoolModel.cost(width: width, height: height) }
    }

    static var maxSide: Int { 8192 }

    let byteLimit: Int
    let idleLimit: Int
    private var idle: [Idle] = []
    private var idleBytes = 0
    private(set) var bytes = 0
    private(set) var created = 0

    var idleCount: Int { idle.count }

    init(byteLimit: Int, idleLimit: Int) {
        self.byteLimit = byteLimit
        self.idleLimit = idleLimit
    }

    static func cost(width: Int, height: Int) -> Int { width * height * 4 }

    mutating func acquire(width: Int, height: Int, make: () -> Texture?) -> Texture? {
        guard width > 0, height > 0, width <= Self.maxSide, height <= Self.maxSide else { return nil }
        if let i = idle.firstIndex(where: { $0.width == width && $0.height == height }) {
            let held = idle.remove(at: i)
            idleBytes -= held.cost
            return held.texture
        }
        let cost = Self.cost(width: width, height: height)
        while bytes + cost > byteLimit, !idle.isEmpty { dropOldest() }
        guard bytes + cost <= byteLimit, let texture = make() else { return nil }
        bytes += cost
        created += 1
        return texture
    }

    mutating func release(_ textures: [(texture: Texture, width: Int, height: Int)]) {
        for t in textures {
            let held = Idle(texture: t.texture, width: t.width, height: t.height)
            idle.append(held)
            idleBytes += held.cost
        }
        while idleBytes > idleLimit, !idle.isEmpty { dropOldest() }
    }

    mutating func drain() {
        bytes -= idleBytes
        idle.removeAll()
        idleBytes = 0
    }

    private mutating func dropOldest() {
        let cost = idle.removeFirst().cost
        bytes -= cost
        idleBytes -= cost
    }
}
