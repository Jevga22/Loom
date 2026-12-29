import CLoomBridge
import LoomBridge
import Foundation
import LoomCore
import LoomSIMD

struct GlyphGPU: Hashable {
    var cellFillGrain = F4.zero
    var countSparseInk = F4.zero
    var codes = SIMD4<UInt32>(repeating: 0)
    var extra = F4.zero
    var live = F4.zero
}

struct GlyphMaterial3D: Hashable {
    let gpu: GlyphGPU
    var water = false
    var ripples: [String] = []
    var variants: [Variant] = []

    struct Variant: Hashable {
        var key: String
        var glyph: GlyphMaterial3D
    }

    static let maxPerScene = 128
    static let maxRipples = 4
    static let baseCell = SIMD2<Float>(0.105, 0.15)

    static func materialKey(_ name: String) -> String { ModelMaterial3D.key(name) }

    var cell: SIMD2<Float> { SIMD2(gpu.cellFillGrain.x, gpu.cellFillGrain.y) }
    var fill: Float { gpu.cellFillGrain.z }
    var cutout: Float { gpu.extra.x }
    var glyphs: [UInt8] {
        let c = gpu.codes
        return (try? loom_particle_letters(.init(words: (c.x, c.y, c.z, c.w)), Int(gpu.countSparseInk.x)).bytes()) ?? []
    }
    var live: LiveGlyphs3D { LiveGlyphs3D(gpu: gpu.live) }

    private init(_ style: LoomGlyphStyle) {
        let c = style.codes.words
        gpu = GlyphGPU(cellFillGrain: style.cell.vector, countSparseInk: style.ink.vector,
                       codes: SIMD4(c.0, c.1, c.2, c.3), extra: style.extra.vector, live: style.live.vector)
    }

    private static let standard = GlyphMaterial3D(LoomRecord(), codes: .ascii, water: false)

    private init(_ record: LoomRecord?, codes: GlyphCodes3D, water: Bool) {
        if !water {
            guard let record else {
                self = Self.standard
                return
            }
            if let last = codes.previous, last.source.sameStorage(as: record) {
                self = last.material
                return
            }
        }
        let bytes = LoomRustPacket(.record(record ?? LoomRecord())).bytes
        let result = loom_glyph_styles(bytes, bytes.count, codes.scalars, codes.scalars.count, codes.extended, water)
        self.init(result.base)
        codes.extend(result.changes)
        if result.variants.id == 0 {
            if !water, codes.extended, result.changes.dropped == 0, let record { codes.previous = (record, self) }
            return
        }
        guard let handle = try? LoomBridgeObject(result.variants) else { return }
        let count = result.variants.length
        var variants = [LoomGlyphStyle](repeating: .init(), count: count)
        guard handle.use({ loom_glyph_variants($0, &variants, count) }) == LOOM_BRIDGE_DONE else { return }
        var cursor = 0
        func children(_ record: LoomRecord?, _ end: Int) -> [Variant] {
            guard case let .record(map)? = record?["alphabets"] else { return [] }
            var items: [Variant] = []
            while cursor < end {
                let style = variants[cursor]
                cursor += 1
                let key = map.keys[style.key]
                var child = GlyphMaterial3D(style)
                if case let .record(fields)? = map[key] { child.variants = children(fields, style.end) }
                items.append(Variant(key: Self.materialKey(key), glyph: child))
            }
            return items
        }
        self.variants = children(record, count)
    }

    init(_ record: LoomRecord?, codes: GlyphCodes3D = .ascii) {
        self.init(record, codes: codes, water: false)
    }

    init(water record: LoomRecord?, codes: GlyphCodes3D = .ascii) {
        self.init(record, codes: codes, water: true)
        water = true
        ripples = (record?["ripples"]?.asList ?? []).compactMap { $0.asString }.filter { !$0.isEmpty }.prefix(Self.maxRipples).map { String($0.prefix(200)) }
    }

    func glyph(forMaterial key: String) -> GlyphMaterial3D? {
        variants.first { $0.key == key }?.glyph
    }
}

struct LiveGlyphs3D: Hashable {
    let gpu: F4
    var rate: Float { gpu.x }
    var motion: Float { gpu.y }
    var wind: Float { gpu.z }
    var enabled: Bool { gpu.w != 0 }
}

final class GlyphCodes3D {
    static let ascii = GlyphCodes3D(extended: false)
    static let firstExtended = 128
    let extended: Bool
    fileprivate var previous: (source: LoomRecord, material: GlyphMaterial3D)?
    private(set) var scalars: [UInt32] = []
    private(set) var dropped = 0

    init(extended: Bool = true) {
        self.extended = extended
    }

    func codes(_ s: String, limit: Int = 16) -> [UInt8] {
        let text = Array(String(s.unicodeScalars.prefix(LoomGlyphScalars.maxScanned)).utf8)
        return accept(loom_glyph_codes(text, text.count, scalars, scalars.count, extended, limit))
    }

    func extend(_ result: LoomGlyphList) {
        if result.additions.id != 0, let extra = try? result.additions.numbers() { scalars += extra }
        if result.dropped != 0 { dropped += result.dropped }
    }

    func accept(_ result: LoomGlyphList) -> [UInt8] {
        extend(result)
        return (try? result.codes.bytes()) ?? []
    }
}

typealias GrassCard = LoomGrassCard

final class GlyphGrass3D {
    static let defaultGlyphs = "/\\|"
    let spec: Value
    let cards: [GrassCard]
    let lo: F3
    let hi: F3
    let sway: Float
    let weight: Int
    let push: [String]
    let pushRadius: Float
    let live: LiveGlyphs3D
    let liveCodes: SIMD4<UInt32>
    let glyphCount: Int
    var upload: AnyObject?

    static func cardBudget(_ trust: LoomTrust) -> Int { loom_grass_budget(trust.rawValue) }

    init(spec: Value, budget: Int, codes: GlyphCodes3D = .ascii) {
        self.spec = spec
        let r: LoomRecord
        if case let .record(rec) = spec { r = rec } else { r = LoomRecord([:]) }
        push = (r["push"]?.asList ?? []).compactMap { $0.asString }.filter { !$0.isEmpty }.prefix(4).map { String($0.prefix(200)) }
        var glyphs = codes.codes(r["glyphs"]?.asString ?? Self.defaultGlyphs).filter { $0 > 32 }
        if glyphs.isEmpty { glyphs = Array(Self.defaultGlyphs.utf8) }
        liveCodes = ParticlesGPU.pack(glyphs)
        glyphCount = min(16, glyphs.count)
        let bytes = LoomRustPacket(spec).bytes
        let field = loom_grass_field(bytes, bytes.count, glyphs, glyphs.count, max(0, budget))
        live = LiveGlyphs3D(gpu: field.live.vector)
        lo = field.lo.vector
        hi = field.hi.vector
        sway = field.sway
        weight = Int(field.weight)
        pushRadius = field.radius
        var out = [GrassCard](repeating: .init(), count: field.blades.length)
        if let handle = try? LoomBridgeObject(field.blades) {
            let count = out.count
            _ = handle.use { loom_grass_blades($0, &out, count) }
        }
        cards = out
    }
}

final class DustPuffs3D {
    private var handle: LoomBridgeObject?
    private var state = LoomDustState()
    var count: Int { state.count }

    func spawn(at point: F3, color: UInt32, time: Double) {
        if handle == nil { handle = try? LoomBridgeObject(loom_dust_open()) }
        guard let handle else { return }
        state = handle.use { loom_dust_spawn($0, .init(point), color, time) }
    }

    func alive(at time: Double) -> Bool { count > 0 && time < state.end }

    func cards(at time: Double, into out: inout [GrassCard]) {
        guard let handle, alive(at: time) else {
            out.removeAll(keepingCapacity: true)
            return
        }
        if count > out.count { out.append(contentsOf: repeatElement(GrassCard(), count: count - out.count)) }
        let written = handle.use { loom_dust_cards($0, time, &out, count) }
        out.removeLast(out.count - written)
    }
}

struct SwaySpec3D: Equatable {
    var wind = true
    var push: [String] = []
    var radius: Float = 1.2
    var stiffness: Float = 6
    var damping: Float = 0.6
    var amount: Float = 1
    var kick: Value = .null

    static let maxPush = 8

    init?(_ value: Value?) {
        guard let value, value != .null, value != .bool(false) else { return nil }
        guard case let .record(r) = value else { return }
        if let w = r["wind"] { wind = w.isTruthy }
        push = (r["push"]?.asList ?? []).compactMap { $0.asString }.filter { !$0.isEmpty }.prefix(Self.maxPush).map { String($0.prefix(200)) }
        radius = Scene3DModel.float(r["radius"], 1.2).clamped(0.05...20)
        stiffness = Scene3DModel.float(r["stiffness"], 6).clamped(0.5...40)
        damping = Scene3DModel.float(r["damping"], 0.6).clamped(0...2)
        amount = Scene3DModel.float(r["amount"], 1).clamped(0...4)
        kick = r["kick"] ?? .null
    }
}

struct SwayState3D {
    var tilt = SIMD2<Float>.zero
    var velocity = SIMD2<Float>.zero
    var kick: Value = .null
    var kicks: UInt32 = 0
    var active = false

    var matrix: M4 {
        let c = loom_sway_matrix(tilt.x, tilt.y).columns
        return M4(columns: (c.0.vector, c.1.vector, c.2.vector, c.3.vector))
    }

    mutating func step(target: SIMD2<Float>, spec: SwaySpec3D, dt: Float) {
        let state = LoomSwayState(x: tilt.x, z: tilt.y, vx: velocity.x, vz: velocity.y)
        let next = loom_sway_step(state, target.x, target.y, spec.stiffness, spec.damping, dt)
        tilt = SIMD2(next.x, next.z)
        velocity = SIMD2(next.vx, next.vz)
    }
}

struct GrassLiveGPU {
    var rates = F4.zero
    var codes = SIMD4<UInt32>(repeating: 0)
}

struct MeshFilter3D: Equatable {
    var hide: [String] = []
    var show: [String] = []

    static let maxPatterns = 64

    init?(_ value: Value?) {
        guard case let .record(r)? = value else { return nil }
        func patterns(_ v: Value?) -> [String] {
            (v?.asList ?? (v.flatMap { $0.asString }.map { [Value.string($0)] } ?? [])).compactMap { $0.asString?.lowercased() }.filter { !$0.isEmpty }.prefix(Self.maxPatterns).map { String($0.prefix(200)) }
        }
        hide = patterns(r["hide"])
        show = patterns(r["show"])
        if hide.isEmpty && show.isEmpty { return nil }
    }

    static func matches(_ pattern: String, _ name: String) -> Bool {
        if pattern == "*" { return true }
        if pattern.hasSuffix(".*") { return name.hasPrefix(String(pattern.dropLast())) || name == String(pattern.dropLast(2)) }
        return name == pattern
    }

    func hides(_ name: String) -> Bool {
        let key = name.lowercased()
        guard hide.contains(where: { Self.matches($0, key) }) else { return false }
        return !show.contains(where: { Self.matches($0, key) })
    }
}
