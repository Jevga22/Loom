import CLoomBridge
import LoomBridge

public enum VoxelMesher {
    static let aoLevels: [Float] = [0.55, 0.72, 0.87, 1.0]

    public static func mesh(_ m: VoxelModel, ambientOcclusion: Bool = true) -> MeshData {
        let answer = loom_3d_voxel_mesh(m.sx, m.sy, m.sz, m.scale, m.palette, m.palette.count, m.cells, m.cells.count, ambientOcclusion)
        guard let surface = try? LoomBridgeObject(answer.data), answer.data.length > 0 else { return MeshData() }
        let count = answer.data.length
        var vertices = [Vertex3D](repeating: .init(), count: count * 4)
        var indices = [UInt32](repeating: 0, count: count * 6)
        guard withExtendedLifetime(surface, {
            loom_3d_voxel_write(surface.id, &vertices, count * 4, &indices, count * 6)
        }) else { return MeshData() }
        return MeshData(vertices: vertices, indices: indices, lo: F3(answer.lo.0, answer.lo.1, answer.lo.2),
                        hi: F3(answer.hi.0, answer.hi.1, answer.hi.2))
    }
}
