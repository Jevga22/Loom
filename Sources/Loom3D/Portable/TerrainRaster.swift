import CLoomBridge
import LoomBridge
import LoomSIMD

extension MeshEntry {
    var rasterData: MeshData? {
        if let data { return data }
        guard let mesh = try? rasterMesh() else { return nil }
        let answer = withExtendedLifetime(mesh) { loom_raster_mesh_data(mesh.id) }
        guard let words = try? answer.numbers() else { return nil }
        data = MeshData.bridgeMesh(words[...])
        return data
    }

    static func unpackedNormal(_ packed: UInt32) -> F3 {
        func axis(_ shift: UInt32) -> Float { Float(Int8(truncatingIfNeeded: packed >> shift)) / 127 }
        return F3(axis(0), axis(8), axis(16))
    }
}
