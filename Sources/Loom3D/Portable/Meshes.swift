import CLoomBridge
import Foundation
import LoomBridge
import LoomSIMD
import LoomWireBytes

public typealias Vertex3D = LoomMeshVertex

extension LoomMeshVertex: @retroactive Equatable {
    public static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.position == rhs.position && lhs.normal == rhs.normal && lhs.color == rhs.color
    }

    @inline(__always)
    init(_ p: F3, _ n: F3, _ color: UInt32) {
        let safe = n.x.isFinite && n.y.isFinite && n.z.isFinite ? n : F3(0, 1, 0)
        self.init(at: p, normal: Self.byte(safe.x) | Self.byte(safe.y) << 8 | Self.byte(safe.z) << 16, color: color)
    }

    @inline(__always)
    private static func byte(_ side: Float) -> UInt32 {
        let value = min(max(side, -1), 1) * 127, whole = Int32(value), rest = value - Float(whole)
        return UInt32(bitPattern: whole + (rest >= 0.5 ? 1 : rest <= -0.5 ? -1 : 0)) & 0xFF
    }

    @inline(__always)
    init(at p: F3, normal: UInt32, color: UInt32) {
        self.init(x: p.x, y: p.y, z: p.z, normal: normal, color: color)
    }

    public var position: F3 { F3(x, y, z) }
}

public struct MeshData {
    public var vertices: [Vertex3D] = []
    public var indices: [UInt32] = []
    public var lo = F3(repeating: 0)
    public var hi = F3(repeating: 0)
    public var triangles: Int { indices.count / 3 }

    var isValidForUpload: Bool {
        !vertices.isEmpty && !indices.isEmpty && indices.count % 3 == 0
            && vertices.allSatisfy { abs($0.x) <= 1e9 && abs($0.y) <= 1e9 && abs($0.z) <= 1e9 }
            && indices.allSatisfy { Int($0) < vertices.count }
    }

    mutating func quad(_ a: F3, _ b: F3, _ c: F3, _ d: F3, _ n: F3, _ colors: (UInt32, UInt32, UInt32, UInt32), flip: Bool = false) {
        let first = Vertex3D(a, n, colors.0)
        quad(first, Vertex3D(at: b, normal: first.normal, color: colors.1), Vertex3D(at: c, normal: first.normal, color: colors.2),
             Vertex3D(at: d, normal: first.normal, color: colors.3), flip: flip)
    }

    mutating func quad(_ a: Vertex3D, _ b: Vertex3D, _ c: Vertex3D, _ d: Vertex3D, flip: Bool) {
        let base = UInt32(vertices.count), first = flip ? base + 1 : base, last = flip ? base : base + 3
        vertices.append(a)
        vertices.append(b)
        vertices.append(c)
        vertices.append(d)
        indices.append(first)
        indices.append(first + 1)
        indices.append(first + 2)
        indices.append(first)
        indices.append(first + 2)
        indices.append(last)
    }

    mutating func computeBounds() {
        guard let first = vertices.first else { return }
        var l = first.position, h = first.position
        for v in vertices {
            l = simd_min(l, v.position)
            h = simd_max(h, v.position)
        }
        lo = l
        hi = h
    }
}

public enum Primitives {
    static let white: UInt32 = 0xFFFF_FFFF

    public static func box() -> MeshData { MeshData.bridgeMesh(try? loom_3d_box().numbers()[...]) }

    public static func card() -> MeshData { MeshData.bridgeMesh(try? loom_3d_card().numbers()[...]) }

    public static func cardGrid(_ cells: Int) -> MeshData {
        MeshData.bridgeMesh(try? loom_3d_card_grid(cells).numbers()[...])
    }

    public static func plane() -> MeshData { MeshData.bridgeMesh(try? loom_3d_plane().numbers()[...]) }

    public static func sphere(segments: Int = 24, rings: Int = 16) -> MeshData {
        MeshData.bridgeMesh(try? loom_3d_sphere(segments, rings).numbers()[...])
    }

    public static func cylinder(segments: Int = 24) -> MeshData {
        MeshData.bridgeMesh(try? loom_3d_cylinder(segments).numbers()[...])
    }
}

public struct VoxelModel {
    public let sx: Int, sy: Int, sz: Int
    public private(set) var cells: [UInt8]
    public private(set) var palette: [UInt32]
    public private(set) var scale: Float

    @inline(__always)
    public func at(_ x: Int, _ y: Int, _ z: Int) -> UInt8 {
        guard x >= 0, y >= 0, z >= 0, x < sx, y < sy, z < sz else { return 0 }
        return cells[x + sx * (z + sz * y)]
    }

    public static let maxSide = 64

    public init?(_ v: Value3DSource) {
        guard v.size.count == 3, v.size.allSatisfy({ $0 >= 1 && $0 <= VoxelModel.maxSide }) else { return nil }
        sx = v.size[0]; sy = v.size[1]; sz = v.size[2]
        let total = sx * sy * sz
        guard !v.palette.isEmpty, v.palette.count <= 64, v.grid.utf8.count <= total * 8 else { return nil }
        let colors = v.palette.map { UInt32(truncatingIfNeeded: $0) }
        let grid = Array(v.grid.utf8)
        let answer = loom_3d_voxels(UInt32(sx), UInt32(sy), UInt32(sz), v.scale, colors, colors.count, grid, grid.count)
        let paletteEnd = colors.count * MemoryLayout<UInt32>.size
        guard let decoded = try? answer.data.bytes(), decoded.count == paletteEnd + total else { return nil }
        scale = answer.scale
        palette = LoomWireBytes.words32(Data(decoded[..<paletteEnd]), in: 0..<paletteEnd)
        cells = Array(decoded[paletteEnd...])
    }

    public init(sx: Int, sy: Int, sz: Int, cells: [UInt8], palette: [UInt32], scale: Float) {
        let dimension = 1...Self.maxSide
        guard dimension.contains(sx), dimension.contains(sy), dimension.contains(sz),
              cells.count == sx * sy * sz, (1...64).contains(palette.count),
              cells.allSatisfy({ Int($0) < palette.count }) else {
            self.sx = 0; self.sy = 0; self.sz = 0
            self.cells = []
            self.palette = []
            self.scale = 1
            return
        }
        self.sx = sx; self.sy = sy; self.sz = sz
        self.cells = cells
        self.palette = palette
        self.scale = scale.isFinite && scale > 0 && scale <= 100 ? scale : 1.0 / 16
    }
}

public struct Value3DSource {
    public var size: [Int]
    public var palette: [Int]
    public var grid: String
    public var scale: Float
}
