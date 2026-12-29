import CLoomBridge
import LoomBridge
import LoomSIMD
import LoomModelPayload

public struct MorphTarget3D {
    fileprivate let data: LoomBridgeObject
    fileprivate let count: Int
    fileprivate let hasNormals: Bool

    private var deltas: [LoomMorphDelta] {
        var result = [LoomMorphDelta](repeating: LoomMorphDelta(), count: count)
        let state = data.use { loom_morph_deltas($0, &result, count) }
        precondition(state == LOOM_BRIDGE_DONE)
        return result
    }

    public var vertices: [UInt32] { deltas.map(\.vertex) }
    public var positions: [F3] { deltas.map { F3($0.x, $0.y, $0.z) } }
    public var normals: [F3] { hasNormals ? deltas.map { F3($0.nx, $0.ny, $0.nz) } : [] }
}

public final class ModelMorph3D {
    let morph: LoomBridgeObject
    public let targets: [MorphTarget3D]
    let byteCost: Int

    init?(_ mesh: ModelPreviewPayload.Mesh) {
        guard !mesh.morphTargets.isEmpty, mesh.morphWeights.count == mesh.morphTargets.count else { return nil }
        var targets: [MorphTarget3D] = []
        for target in mesh.morphTargets {
            let answer = loom_morph_target(mesh.vertexCount, target.positions, target.positions.count,
                                           target.normals, target.normals.count, mesh.normals, mesh.normals.count)
            guard let data = try? LoomBridgeObject(answer) else { return nil }
            targets.append(MorphTarget3D(data: data, count: answer.length, hasNormals: !target.normals.isEmpty))
        }
        let answer = withExtendedLifetime(targets) { loom_morph_make(targets.map(\.data.id), mesh.morphWeights, targets.count) }
        guard let morph = try? LoomBridgeObject(answer) else { return nil }
        self.morph = morph
        self.targets = targets
        byteCost = targets.reduce((targets.count + answer.length) * 4) {
            $0 + $1.count * (4 + ($1.hasNormals ? 2 : 1) * MemoryLayout<F3>.stride)
        }
    }

    @discardableResult
    public func apply(_ input: some Collection<Float>, to base: [ModelVertex3D], into out: inout [ModelVertex3D]) -> Bool {
        let weights = Array(input)
        func deform(_ output: inout [ModelVertex3D]) -> Bool {
            morph.use { loom_morph_apply($0, weights, weights.count, base, &output, base.count) == LOOM_BRIDGE_DONE }
        }
        if out.count == base.count { return deform(&out) }
        var fresh = base
        guard deform(&fresh) else { return false }
        out = fresh
        return true
    }
}

final class MorphedMesh3D {
    let rasterAsset = RasterAsset3D()
    private(set) var vertices: [ModelVertex3D] = []
    private var weights: [Float] = []
    var upload: ModelUpload3D?

    func update(_ morph: ModelMorph3D, _ weights: ArraySlice<Float>, base: [ModelVertex3D]) {
        guard !self.weights.elementsEqual(weights) else { return }
        rasterAsset.clear()
        self.weights = Array(weights)
        morph.apply(self.weights, to: base, into: &vertices)
        upload = nil
    }
}
