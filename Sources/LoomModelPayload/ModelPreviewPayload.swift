import CLoomBridge
import Foundation
import LoomBridge
import LoomWireBytes
import LoomSIMD

public enum ModelPreviewPayloadError: Error, Equatable {
    case malformed
    case limitExceeded
    case empty
}

public struct ModelPreviewPayload: Equatable {
    public static let maxPositionMagnitude: Float = 1e9

    public enum Lighting: UInt32 {
        case blinn = 0
        case physicallyBased = 1
        case lambert = 2
        case phong = 3
        case constant = 4
    }

    public struct Mesh: Equatable {
        public var positions: [Float]
        public var normals: [Float]
        public var texcoords: [Float]
        public var indices: [UInt32]
        public var material: Int32
        public var jointIndices: [UInt16]
        public var jointWeights: [Float]
        public var name: String
        public var cards: [Float]
        public var colors: [UInt8]
        public var morphTargets: [MorphTarget]
        public var morphWeights: [Float]

        public init(
            positions: [Float],
            normals: [Float],
            texcoords: [Float],
            indices: [UInt32],
            material: Int32,
            jointIndices: [UInt16] = [],
            jointWeights: [Float] = [],
            name: String = "",
            cards: [Float] = [],
            colors: [UInt8] = [],
            morphTargets: [MorphTarget] = [],
            morphWeights: [Float] = []
        ) {
            self.name = name
            self.cards = cards
            self.colors = colors
            self.morphTargets = morphTargets
            self.morphWeights = morphWeights
            self.positions = positions
            self.normals = normals
            self.texcoords = texcoords
            self.indices = indices
            self.material = material
            self.jointIndices = jointIndices
            self.jointWeights = jointWeights
        }

        public var vertexCount: Int {
            return positions.count / 3
        }

        public var triangleCount: Int {
            return indices.count / 3
        }

        public var isSkinned: Bool {
            return !jointIndices.isEmpty
        }
    }

    public enum Coverage: Equatable {
        case opaque
        case mask(cutoff: Float)
        case blend
    }

    public struct Wrap: Equatable {
        public enum Mode: UInt32 {
            case `repeat` = 0
            case clamp = 1
            case mirror = 2
        }

        public var u: Mode
        public var v: Mode

        public init(u: Mode = .repeat, v: Mode = .repeat) {
            self.u = u
            self.v = v
        }

        fileprivate var code: UInt32 { u.rawValue | v.rawValue << 2 }

        fileprivate init?(code: UInt32) {
            guard code < 16, let u = Mode(rawValue: code & 3), let v = Mode(rawValue: code >> 2) else { return nil }
            self.init(u: u, v: v)
        }
    }

    public struct Emission: Equatable {
        public var color: SIMD3<Float>
        public var texture: Int32
        public var wrap: Wrap

        public init(color: SIMD3<Float> = .zero, texture: Int32 = -1, wrap: Wrap = Wrap()) {
            self.color = color
            self.texture = texture
            self.wrap = wrap
        }
    }

    public struct Material: Equatable {
        public var color: SIMD4<Float>
        public var metalness: Float
        public var roughness: Float
        public var texture: Int32
        public var lighting: Lighting
        public var isDoubleSided: Bool
        public var name: String
        public var coverage: Coverage
        public var wrap: Wrap
        public var emission: Emission
        public var normalTexture: Int32
        public var normalScale: Float
        public var finishTexture: Int32

        public init(color: SIMD4<Float>, metalness: Float, roughness: Float, texture: Int32, lighting: Lighting, isDoubleSided: Bool, name: String = "",
                    coverage: Coverage = .opaque, wrap: Wrap = Wrap(), emission: Emission = Emission(), normalTexture: Int32 = -1, normalScale: Float = 1, finishTexture: Int32 = -1) {
            self.color = color
            self.metalness = metalness
            self.roughness = roughness
            self.texture = texture
            self.lighting = lighting
            self.isDoubleSided = isDoubleSided
            self.name = name
            self.coverage = coverage
            self.wrap = wrap
            self.emission = emission
            self.normalTexture = normalTexture
            self.normalScale = normalScale
            self.finishTexture = finishTexture
        }

        fileprivate var isExtended: Bool { coverage != .opaque || wrap != Wrap() || emission != Emission() }
        fileprivate var hasSurfaceMaps: Bool { normalTexture >= 0 || finishTexture >= 0 }
    }

    public struct Texture: Equatable {
        public var width: Int
        public var height: Int
        public var pixels: Data

        public init(width: Int, height: Int, pixels: Data) {
            self.width = width
            self.height = height
            self.pixels = pixels
        }
    }

    public struct Joint: Equatable {
        public var name: String
        public var parentIndex: Int32
        public var bindTranslation: SIMD3<Float>
        public var bindRotation: SIMD4<Float>
        public var bindScale: SIMD3<Float>
        public var inverseBindMatrix: simd_float4x4

        public init(
            name: String,
            parentIndex: Int32,
            bindTranslation: SIMD3<Float> = .zero,
            bindRotation: SIMD4<Float> = SIMD4(0, 0, 0, 1),
            bindScale: SIMD3<Float> = SIMD3(1, 1, 1),
            inverseBindMatrix: simd_float4x4 = matrix_identity_float4x4
        ) {
            self.name = name
            self.parentIndex = parentIndex
            self.bindTranslation = bindTranslation
            self.bindRotation = bindRotation
            self.bindScale = bindScale
            self.inverseBindMatrix = inverseBindMatrix
        }
    }

    public struct Skeleton: Equatable {
        public var joints: [Joint]

        public init(joints: [Joint]) {
            self.joints = joints
        }
    }

    public struct AnimationTrack: Equatable {
        public var jointIndex: UInt32
        public var times: [Float]
        public var translations: [Float]
        public var rotations: [Float]
        public var scales: [Float]

        public init(
            jointIndex: UInt32,
            times: [Float],
            translations: [Float] = [],
            rotations: [Float] = [],
            scales: [Float] = []
        ) {
            self.jointIndex = jointIndex
            self.times = times
            self.translations = translations
            self.rotations = rotations
            self.scales = scales
        }
    }

    public struct AnimationEvent: Equatable {
        public var time: Float
        public var name: String

        public init(time: Float, name: String) {
            self.time = time
            self.name = name
        }
    }

    public struct AnimationClip: Equatable {
        public var name: String
        public var duration: Float
        public var tracks: [AnimationTrack]
        public var events: [AnimationEvent]

        public init(name: String, duration: Float, tracks: [AnimationTrack], events: [AnimationEvent] = []) {
            self.name = name
            self.duration = duration
            self.tracks = tracks
            self.events = events
        }
    }

    public var meshes: [Mesh]
    public var materials: [Material]
    public var textures: [Texture]
    public var skeleton: Skeleton?
    public var animations: [AnimationClip]
    public var morphClips: [MorphClip]

    public init(
        meshes: [Mesh],
        materials: [Material],
        textures: [Texture],
        skeleton: Skeleton? = nil,
        animations: [AnimationClip] = [],
        morphClips: [MorphClip] = []
    ) {
        self.meshes = meshes
        self.materials = materials
        self.textures = textures
        self.skeleton = skeleton
        self.animations = animations
        self.morphClips = morphClips
    }

    public static let magic: UInt32 = 0x334D_4754
    public static let version: UInt32 = 1
    public static let versionSkinned: UInt32 = 2
    public static let versionSurfaces: UInt32 = 3
    private static let doubleSidedFlag: UInt32 = 1
    private static let namedFlag: UInt32 = 2
    private static let extendedFlag: UInt32 = 4
    private static let extensionBytes = 32
    private static let normalMapFlag: UInt32 = 256
    private static let finishMapFlag: UInt32 = 512
    private static let normalsFlag: UInt32 = 1
    private static let texcoordsFlag: UInt32 = 2
    private static let skinFlag: UInt32 = 4
    private static let meshNamedFlag: UInt32 = 8
    private static let cardsFlag: UInt32 = 16
    private static let colorsFlag: UInt32 = 32
    private static let morphFlag: UInt32 = 64
    public static let maxCardOffset: Float = 30
    private static let trackTranslationFlag: UInt32 = 1
    private static let trackRotationFlag: UInt32 = 2
    private static let trackScaleFlag: UInt32 = 4

    public var requiresVersion3: Bool { hasMorphs || materials.contains { $0.isExtended || $0.hasSurfaceMaps } || meshes.contains { !$0.colors.isEmpty } }

    public var requiresVersion2: Bool {
        if requiresVersion3 || skeleton != nil || !animations.isEmpty || materials.contains(where: { !$0.name.isEmpty }) || meshes.contains(where: { !$0.name.isEmpty || !$0.cards.isEmpty }) {
            return true
        }
        return meshes.contains { !$0.jointIndices.isEmpty || !$0.jointWeights.isEmpty }
    }

    public func estimatedEncodedBytes() -> Int? {
        var total = requiresVersion2 || requiresVersion3 ? 32 : 20
        func add(_ amount: Int) -> Bool {
            guard amount >= 0 else { return false }
            let (next, overflow) = total.addingReportingOverflow(amount)
            guard !overflow else { return false }
            total = next
            return true
        }
        func addMul(_ count: Int, _ stride: Int) -> Bool {
            guard count >= 0, stride >= 0 else { return false }
            let (product, overflow) = count.multipliedReportingOverflow(by: stride)
            guard !overflow else { return false }
            return add(product)
        }
        guard addMul(materials.count, 36) else { return nil }
        for material in materials where !material.name.isEmpty {
            guard add(4), add(material.name.utf8.count) else { return nil }
        }
        guard addMul(materials.count { $0.isExtended }, Self.extensionBytes) else { return nil }
        for material in materials {
            guard add((material.normalTexture >= 0 ? 8 : 0) + (material.finishTexture >= 0 ? 4 : 0)) else { return nil }
        }
        for texture in textures {
            guard add(8), add(texture.pixels.count) else { return nil }
        }
        for mesh in meshes {
            guard add(16), add(mesh.name.isEmpty ? 0 : 4 + mesh.name.utf8.count),
                  addMul(mesh.positions.count, 4),
                  addMul(mesh.normals.count, 4),
                  addMul(mesh.texcoords.count, 4),
                  addMul(mesh.jointIndices.count, 2),
                  addMul(mesh.jointWeights.count, 4),
                  addMul(mesh.cards.count, 4),
                  add(mesh.colors.count),
                  addMul(mesh.indices.count, 4) else {
                return nil
            }
            guard !mesh.morphTargets.isEmpty else { continue }
            guard add(4), addMul(mesh.morphWeights.count, 4) else { return nil }
            for target in mesh.morphTargets {
                guard add(4), addMul(target.positions.count, 4), addMul(target.normals.count, 4) else { return nil }
            }
        }
        if let skeleton {
            for joint in skeleton.joints {
                guard add(4 + joint.name.utf8.count + 4 + 26 * 4) else { return nil }
            }
        }
        for clip in animations {
            guard add(4 + clip.name.utf8.count + 12) else { return nil }
            for track in clip.tracks {
                guard add(12),
                      addMul(track.times.count, 4),
                      addMul(track.translations.count, 4),
                      addMul(track.rotations.count, 4),
                      addMul(track.scales.count, 4) else {
                    return nil
                }
            }
            for event in clip.events {
                guard add(8 + event.name.utf8.count) else { return nil }
            }
        }
        guard hasMorphs else { return total }
        guard add(4) else { return nil }
        for clip in morphClips {
            guard add(4 + clip.name.utf8.count + 8) else { return nil }
            for track in clip.tracks {
                guard add(8), addMul(track.times.count, 4), addMul(track.weights.count, 4) else { return nil }
            }
        }
        return total
    }

    static func isValidName(_ name: String, maxBytes: Int) -> Bool {
        let utf8 = name.utf8
        guard !utf8.isEmpty, utf8.count <= maxBytes else {
            return false
        }
        return !utf8.contains { $0 < 32 || $0 == 47 || $0 == 92 || $0 == 127 }
    }

    private static func isValidQuaternion(_ q: SIMD4<Float>) -> Bool {
        guard q.x.isFinite, q.y.isFinite, q.z.isFinite, q.w.isFinite else {
            return false
        }
        let lenSq = simd_length_squared(q)
        return lenSq.isFinite && lenSq >= 0.96 && lenSq <= 1.04
    }

    private static func isValidMatrix(_ m: simd_float4x4) -> Bool {
        let cols = [m.columns.0, m.columns.1, m.columns.2, m.columns.3]
        for c in cols {
            guard c.x.isFinite, c.y.isFinite, c.z.isFinite, c.w.isFinite else {
                return false
            }
        }
        return true
    }

    private static func allFinite(_ values: [Float]) -> Bool {
        let largest = values.reduce(UInt32(0)) { max($0, $1.bitPattern & 0x7fff_ffff) }
        return largest < Float.infinity.bitPattern
    }

    public func validate(limits: ModelPreviewLimits) throws {
        guard let encodedBytes = estimatedEncodedBytes(), encodedBytes <= limits.maxPayloadBytes else {
            throw ModelPreviewPayloadError.limitExceeded
        }
        guard materials.count <= limits.maxMaterials, textures.count <= limits.maxTextures, meshes.count <= limits.maxMeshes else {
            throw ModelPreviewPayloadError.limitExceeded
        }
        guard !meshes.isEmpty else {
            throw ModelPreviewPayloadError.empty
        }
        let jointCount: Int
        if let skeleton {
            guard !skeleton.joints.isEmpty else {
                throw ModelPreviewPayloadError.malformed
            }
            guard skeleton.joints.count <= limits.maxJoints, skeleton.joints.count <= Int(UInt16.max) else {
                throw ModelPreviewPayloadError.limitExceeded
            }
            jointCount = skeleton.joints.count
            for joint in skeleton.joints {
                guard Self.isValidName(joint.name, maxBytes: limits.maxNameBytes) else {
                    throw ModelPreviewPayloadError.malformed
                }
                guard joint.parentIndex >= -1, Int(joint.parentIndex) < jointCount else {
                    throw ModelPreviewPayloadError.malformed
                }
                guard joint.bindTranslation.x.isFinite, joint.bindTranslation.y.isFinite, joint.bindTranslation.z.isFinite,
                      joint.bindScale.x.isFinite, joint.bindScale.y.isFinite, joint.bindScale.z.isFinite,
                      Self.isValidQuaternion(joint.bindRotation),
                      Self.isValidMatrix(joint.inverseBindMatrix) else {
                    throw ModelPreviewPayloadError.malformed
                }
            }
            var visit = [UInt8](repeating: 0, count: jointCount)
            for start in 0 ..< jointCount where visit[start] == 0 {
                var current = start
                var steps = 0
                while current >= 0 {
                    if visit[current] == 1 {
                        throw ModelPreviewPayloadError.malformed
                    }
                    if visit[current] == 2 {
                        break
                    }
                    visit[current] = 1
                    steps += 1
                    guard steps <= jointCount else {
                        throw ModelPreviewPayloadError.malformed
                    }
                    let next = Int(skeleton.joints[current].parentIndex)
                    if next < 0 {
                        break
                    }
                    current = next
                }
                current = start
                while current >= 0 && visit[current] == 1 {
                    visit[current] = 2
                    let next = Int(skeleton.joints[current].parentIndex)
                    current = next
                }
            }
        } else {
            jointCount = 0
        }

        guard animations.count <= limits.maxAnimationClips else {
            throw ModelPreviewPayloadError.limitExceeded
        }
        if !animations.isEmpty && jointCount == 0 {
            throw ModelPreviewPayloadError.malformed
        }

        var textureBytes = 0
        for texture in textures {
            guard texture.width >= 1, texture.height >= 1, texture.width <= limits.maxTextureDimension, texture.height <= limits.maxTextureDimension else {
                throw ModelPreviewPayloadError.limitExceeded
            }
            let (pixels, overflow1) = texture.width.multipliedReportingOverflow(by: texture.height)
            let (byteCount, overflow2) = pixels.multipliedReportingOverflow(by: 4)
            guard !overflow1, !overflow2, texture.pixels.count == byteCount else {
                throw ModelPreviewPayloadError.malformed
            }
            let (nextTextureBytes, overflow3) = textureBytes.addingReportingOverflow(texture.pixels.count)
            guard !overflow3, nextTextureBytes <= limits.maxTextureBytes else {
                throw ModelPreviewPayloadError.limitExceeded
            }
            textureBytes = nextTextureBytes
        }

        func validateOptionalName(_ name: String) throws {
            guard name.utf8.count <= limits.maxNameBytes else { throw ModelPreviewPayloadError.limitExceeded }
            guard !name.utf8.contains(0) else { throw ModelPreviewPayloadError.malformed }
        }

        for material in materials {
            try validateOptionalName(material.name)
            let values = [material.color.x, material.color.y, material.color.z, material.color.w, material.metalness, material.roughness]
            guard values.allSatisfy({ $0.isFinite && $0 >= 0 && $0 <= 1 }) else {
                throw ModelPreviewPayloadError.malformed
            }
            guard [material.texture, material.emission.texture, material.normalTexture, material.finishTexture].allSatisfy({ $0 >= -1 && Int($0) < textures.count }), material.normalScale.isFinite else {
                throw ModelPreviewPayloadError.malformed
            }
            let glow = material.emission.color
            guard [glow.x, glow.y, glow.z].allSatisfy({ $0 >= 0 && $0 <= 1 }) else { throw ModelPreviewPayloadError.malformed }
            if case let .mask(cutoff) = material.coverage {
                guard cutoff >= 0, cutoff <= 1 else { throw ModelPreviewPayloadError.malformed }
            }
        }

        var vertices = 0
        var triangles = 0
        for mesh in meshes {
            try validateOptionalName(mesh.name)
            let vertexCount = mesh.vertexCount
            guard vertexCount >= 1, mesh.positions.count == vertexCount * 3, !mesh.indices.isEmpty, mesh.indices.count % 3 == 0 else {
                throw ModelPreviewPayloadError.malformed
            }
            guard mesh.normals.isEmpty || mesh.normals.count == vertexCount * 3, mesh.texcoords.isEmpty || mesh.texcoords.count == vertexCount * 2 else {
                throw ModelPreviewPayloadError.malformed
            }
            guard mesh.jointIndices.isEmpty == mesh.jointWeights.isEmpty else {
                throw ModelPreviewPayloadError.malformed
            }
            guard mesh.cards.isEmpty || mesh.cards.count == vertexCount * 2, mesh.cards.allSatisfy({ abs($0) <= ModelPreviewPayload.maxCardOffset }) else {
                throw ModelPreviewPayloadError.malformed
            }
            guard mesh.colors.isEmpty || mesh.colors.count == vertexCount * 4 else { throw ModelPreviewPayloadError.malformed }
            if !mesh.jointIndices.isEmpty {
                guard jointCount > 0, mesh.jointIndices.count == vertexCount * 4, mesh.jointWeights.count == vertexCount * 4 else {
                    throw ModelPreviewPayloadError.malformed
                }
            }
            guard mesh.material >= -1, Int(mesh.material) < materials.count else {
                throw ModelPreviewPayloadError.malformed
            }
            let (nextVertices, vOverflow) = vertices.addingReportingOverflow(vertexCount)
            let (nextTriangles, tOverflow) = triangles.addingReportingOverflow(mesh.triangleCount)
            guard !vOverflow, !tOverflow, nextVertices <= limits.maxVertices, nextTriangles <= limits.maxTriangles else {
                throw ModelPreviewPayloadError.limitExceeded
            }
            vertices = nextVertices
            triangles = nextTriangles
            guard Self.allFinite(mesh.positions), Self.allFinite(mesh.normals), Self.allFinite(mesh.texcoords) else {
                throw ModelPreviewPayloadError.malformed
            }
            if !mesh.jointIndices.isEmpty {
                var base = 0
                for _ in 0 ..< vertexCount {
                    let j0 = Int(mesh.jointIndices[base])
                    let j1 = Int(mesh.jointIndices[base + 1])
                    let j2 = Int(mesh.jointIndices[base + 2])
                    let j3 = Int(mesh.jointIndices[base + 3])
                    guard j0 < jointCount, j1 < jointCount, j2 < jointCount, j3 < jointCount else {
                        throw ModelPreviewPayloadError.malformed
                    }
                    let w0 = mesh.jointWeights[base]
                    let w1 = mesh.jointWeights[base + 1]
                    let w2 = mesh.jointWeights[base + 2]
                    let w3 = mesh.jointWeights[base + 3]
                    guard w0.isFinite, w1.isFinite, w2.isFinite, w3.isFinite,
                          w0 >= 0, w1 >= 0, w2 >= 0, w3 >= 0,
                          w0 <= 1.01, w1 <= 1.01, w2 <= 1.01, w3 <= 1.01 else {
                        throw ModelPreviewPayloadError.malformed
                    }
                    let sum = w0 + w1 + w2 + w3
                    guard sum.isFinite, abs(sum - 1) <= 0.02 else {
                        throw ModelPreviewPayloadError.malformed
                    }
                    base += 4
                }
            }
            let bound = UInt32(vertexCount)
            guard mesh.indices.reduce(0, { max($0, $1) }) < bound else {
                throw ModelPreviewPayloadError.malformed
            }
        }

        var totalKeyframes = 0
        var clipNames = Set<String>()
        for clip in animations {
            guard Self.isValidName(clip.name, maxBytes: limits.maxNameBytes),
                  clipNames.insert(clip.name).inserted else {
                throw ModelPreviewPayloadError.malformed
            }
            guard clip.duration.isFinite, clip.duration >= 0, clip.duration <= limits.maxAnimationDuration else {
                throw ModelPreviewPayloadError.malformed
            }
            guard clip.tracks.count <= jointCount else {
                throw ModelPreviewPayloadError.limitExceeded
            }
            guard clip.events.count <= limits.maxEventsPerClip else {
                throw ModelPreviewPayloadError.limitExceeded
            }
            var seenJoint = [Bool](repeating: false, count: jointCount)
            for track in clip.tracks {
                let ji = Int(track.jointIndex)
                guard ji >= 0, ji < jointCount, !seenJoint[ji] else {
                    throw ModelPreviewPayloadError.malformed
                }
                seenJoint[ji] = true
                let kCount = track.times.count
                guard kCount >= 1 else {
                    throw ModelPreviewPayloadError.malformed
                }
                guard kCount <= limits.maxKeyframesPerTrack else {
                    throw ModelPreviewPayloadError.limitExceeded
                }
                let (nextTotal, kOverflow) = totalKeyframes.addingReportingOverflow(kCount)
                guard !kOverflow, nextTotal <= limits.maxTotalKeyframes else {
                    throw ModelPreviewPayloadError.limitExceeded
                }
                totalKeyframes = nextTotal
                let hasT = !track.translations.isEmpty
                let hasR = !track.rotations.isEmpty
                let hasS = !track.scales.isEmpty
                guard hasT || hasR || hasS else {
                    throw ModelPreviewPayloadError.malformed
                }
                guard (!hasT || track.translations.count == kCount * 3),
                      (!hasR || track.rotations.count == kCount * 4),
                      (!hasS || track.scales.count == kCount * 3) else {
                    throw ModelPreviewPayloadError.malformed
                }
                var prev: Float = -1
                for t in track.times {
                    guard t.isFinite, t >= 0, t <= clip.duration + 0.01, t >= prev else {
                        throw ModelPreviewPayloadError.malformed
                    }
                    prev = t
                }
                guard track.translations.allSatisfy({ $0.isFinite }), track.scales.allSatisfy({ $0.isFinite }) else {
                    throw ModelPreviewPayloadError.malformed
                }
                if hasR {
                    var offset = 0
                    for _ in 0 ..< kCount {
                        let q = SIMD4<Float>(track.rotations[offset], track.rotations[offset + 1], track.rotations[offset + 2], track.rotations[offset + 3])
                        guard Self.isValidQuaternion(q) else {
                            throw ModelPreviewPayloadError.malformed
                        }
                        offset += 4
                    }
                }
            }
            for event in clip.events {
                guard Self.isValidName(event.name, maxBytes: limits.maxNameBytes),
                      event.time.isFinite, event.time >= 0, event.time <= clip.duration + 0.01 else {
                    throw ModelPreviewPayloadError.malformed
                }
            }
        }
        try validateMorphs(limits: limits)
    }

    public func encoded(forceVersion2: Bool = false) -> Data {
        let useV3 = requiresVersion3
        let useV2 = forceVersion2 || requiresVersion2 || useV3
        var writer = ModelPreviewWriter()
        writer.u32(ModelPreviewPayload.magic)
        writer.u32(requiresVersion3 ? ModelPreviewPayload.versionSurfaces : (useV2 ? ModelPreviewPayload.versionSkinned : ModelPreviewPayload.version))
        writer.u32(UInt32(materials.count))
        writer.u32(UInt32(textures.count))
        writer.u32(UInt32(meshes.count))
        if useV2 {
            writer.u32(UInt32(skeleton?.joints.count ?? 0))
            writer.u32(UInt32(animations.count))
            writer.u32(0)
        }
        for material in materials {
            writer.floats([material.color.x, material.color.y, material.color.z, material.color.w, material.metalness, material.roughness])
            writer.u32(UInt32(bitPattern: material.texture))
            writer.u32(material.lighting.rawValue)
            let named = useV2 && !material.name.isEmpty
            let maps = (material.normalTexture >= 0 ? ModelPreviewPayload.normalMapFlag : 0) | (material.finishTexture >= 0 ? ModelPreviewPayload.finishMapFlag : 0)
            writer.u32((material.isDoubleSided ? ModelPreviewPayload.doubleSidedFlag : 0) | (named ? ModelPreviewPayload.namedFlag : 0)
                | (material.isExtended ? ModelPreviewPayload.extendedFlag : 0) | maps)
            if named { writer.string(material.name) }
            if material.isExtended { writer.surface(material) }
            if material.normalTexture >= 0 {
                writer.u32(UInt32(bitPattern: material.normalTexture))
                writer.floats([material.normalScale])
            }
            if material.finishTexture >= 0 { writer.u32(UInt32(bitPattern: material.finishTexture)) }
        }
        for texture in textures {
            writer.u32(UInt32(texture.width))
            writer.u32(UInt32(texture.height))
            writer.bytes(texture.pixels)
        }
        for mesh in meshes {
            var flags: UInt32 = 0
            if !mesh.normals.isEmpty {
                flags |= ModelPreviewPayload.normalsFlag
            }
            if !mesh.texcoords.isEmpty {
                flags |= ModelPreviewPayload.texcoordsFlag
            }
            if useV2 && !mesh.jointIndices.isEmpty {
                flags |= ModelPreviewPayload.skinFlag
            }
            if useV2 && !mesh.name.isEmpty {
                flags |= ModelPreviewPayload.meshNamedFlag
            }
            if useV2 && !mesh.cards.isEmpty {
                flags |= ModelPreviewPayload.cardsFlag
            }
            if !mesh.colors.isEmpty { flags |= ModelPreviewPayload.colorsFlag }
            if !mesh.morphTargets.isEmpty { flags |= ModelPreviewPayload.morphFlag }
            writer.u32(UInt32(mesh.vertexCount))
            writer.u32(UInt32(mesh.triangleCount))
            writer.u32(flags)
            writer.u32(UInt32(bitPattern: mesh.material))
            if useV2 && !mesh.name.isEmpty { writer.string(mesh.name) }
            writer.floats(mesh.positions)
            if !mesh.normals.isEmpty {
                writer.floats(mesh.normals)
            }
            if !mesh.texcoords.isEmpty {
                writer.floats(mesh.texcoords)
            }
            if useV2 && !mesh.jointIndices.isEmpty {
                writer.u16s(mesh.jointIndices)
                writer.floats(mesh.jointWeights)
            }
            if useV2 && !mesh.cards.isEmpty {
                writer.floats(mesh.cards)
            }
            if !mesh.colors.isEmpty { writer.bytes(Data(mesh.colors)) }
            if !mesh.morphTargets.isEmpty { Self.write(mesh.morphTargets, weights: mesh.morphWeights, to: &writer) }
            writer.indices(mesh.indices)
        }
        if useV2 {
            if let skeleton {
                for joint in skeleton.joints {
                    writer.string(joint.name)
                    writer.u32(UInt32(bitPattern: joint.parentIndex))
                    let m = joint.inverseBindMatrix
                    writer.floats([
                        joint.bindTranslation.x, joint.bindTranslation.y, joint.bindTranslation.z,
                        joint.bindRotation.x, joint.bindRotation.y, joint.bindRotation.z, joint.bindRotation.w,
                        joint.bindScale.x, joint.bindScale.y, joint.bindScale.z,
                        m.columns.0.x, m.columns.0.y, m.columns.0.z, m.columns.0.w,
                        m.columns.1.x, m.columns.1.y, m.columns.1.z, m.columns.1.w,
                        m.columns.2.x, m.columns.2.y, m.columns.2.z, m.columns.2.w,
                        m.columns.3.x, m.columns.3.y, m.columns.3.z, m.columns.3.w,
                    ])
                }
            }
            for clip in animations {
                writer.string(clip.name)
                writer.u32(clip.duration.bitPattern)
                writer.u32(UInt32(clip.tracks.count))
                writer.u32(UInt32(clip.events.count))
                for track in clip.tracks {
                    var flags: UInt32 = 0
                    if !track.translations.isEmpty { flags |= ModelPreviewPayload.trackTranslationFlag }
                    if !track.rotations.isEmpty { flags |= ModelPreviewPayload.trackRotationFlag }
                    if !track.scales.isEmpty { flags |= ModelPreviewPayload.trackScaleFlag }
                    writer.u32(track.jointIndex)
                    writer.u32(UInt32(track.times.count))
                    writer.u32(flags)
                    writer.floats(track.times)
                    if !track.translations.isEmpty { writer.floats(track.translations) }
                    if !track.rotations.isEmpty { writer.floats(track.rotations) }
                    if !track.scales.isEmpty { writer.floats(track.scales) }
                }
                for event in clip.events {
                    writer.u32(event.time.bitPattern)
                    writer.string(event.name)
                }
            }
        }
        if hasMorphs { Self.write(morphClips, to: &writer) }
        return writer.data
    }

    public static func decode(_ data: Data, limits: ModelPreviewLimits) throws -> ModelPreviewPayload {
        let numbers = limits.words
        var step = loom_model_walk(0, [], 0, UInt64(data.startIndex), data.count, numbers, numbers.count)
        while step.end > step.start {
            let window = [UInt8](data[Int(step.start) ..< Int(step.end)])
            step = loom_model_walk(step.answer.id, window, window.count, UInt64(data.startIndex), data.count, numbers, numbers.count)
        }
        guard step.answer.state == LOOM_BRIDGE_DONE, let kept = try? LoomBridgeObject(step.answer) else {
            throw ModelPreviewPayloadError.malformed
        }
        return try ModelPreviewPayload(table: step.answer.length, from: kept, lending: data)
    }

    package init(table count: Int, from kept: LoomBridgeObject, lending source: Data? = nil) throws {
        var table = try ModelPreviewTable(kept, count: count, lending: source)
        let materialCount = try table.count()
        let textureCount = try table.count()
        let meshCount = try table.count()
        let jointCount = try table.count()
        let clipCount = try table.count()
        let morphClipCount = try table.count()
        materials = try table.list(materialCount) { try $0.material() }
        textures = try table.list(textureCount) { Texture(width: try $0.count(), height: try $0.count(), pixels: Data(try $0.bytes())) }
        meshes = try table.list(meshCount) { try $0.mesh() }
        let joints = try table.list(jointCount) { try $0.joint() }
        skeleton = joints.isEmpty ? nil : Skeleton(joints: joints)
        animations = try table.list(clipCount) { try $0.clip() }
        morphClips = try table.list(morphClipCount) { table in
            let name = try table.name()
            let duration = try table.float()
            let tracks = try table.list(try table.count()) {
                MorphTrack(meshIndex: try $0.word(), times: try $0.floats(), weights: try $0.floats())
            }
            return MorphClip(name: name, duration: duration, tracks: tracks)
        }
        guard table.isFinished else {
            throw ModelPreviewPayloadError.malformed
        }
    }
}

struct ModelPreviewTable {
    private let kept: LoomBridgeObject
    private let source: Data?
    private let words: [UInt32]
    private var offset = 0
    private var block = 1

    init(_ kept: LoomBridgeObject, count: Int, lending source: Data?) throws {
        var words = [UInt32](repeating: 0, count: count)
        guard count > 0, kept.use({ loom_gltf_indices($0, 0, &words, count) }) else {
            throw ModelPreviewPayloadError.malformed
        }
        guard count > 1 else {
            throw words[0] == 2 ? ModelPreviewPayloadError.limitExceeded : (words[0] == 3 ? .empty : .malformed)
        }
        self.kept = kept
        self.source = source
        self.words = words
    }

    var isFinished: Bool {
        offset == words.count
    }

    mutating func word() throws -> UInt32 {
        guard offset < words.count else {
            throw ModelPreviewPayloadError.malformed
        }
        offset += 1
        return words[offset - 1]
    }

    mutating func count() throws -> Int {
        Int(try word())
    }

    mutating func index() throws -> Int32 {
        Int32(bitPattern: try word())
    }

    mutating func float() throws -> Float {
        Float(bitPattern: try word())
    }

    mutating func name() throws -> String {
        let letters = try list(try count()) { UInt8(truncatingIfNeeded: try $0.word()) }
        return String(decoding: letters, as: UTF8.self)
    }

    mutating func list<T>(_ count: Int, _ item: (inout ModelPreviewTable) throws -> T) throws -> [T] {
        guard count <= words.count - offset else {
            throw ModelPreviewPayloadError.malformed
        }
        var items: [T] = []
        items.reserveCapacity(count)
        for _ in 0 ..< count {
            items.append(try item(&self))
        }
        return items
    }

    private mutating func values<Value>(
        _ zero: Value,
        lent: (Data, Range<Int>) -> [Value],
        handed: (UInt64, Int, inout [Value]) -> Bool
    ) throws -> [Value] {
        let count = try count()
        guard count > 0 else {
            return []
        }
        var values: [Value]
        if let source {
            let start = UInt64(try word()) | UInt64(try word()) << 32
            let end = UInt64(try word()) | UInt64(try word()) << 32
            values = lent(source, Int(start) ..< Int(end))
        } else {
            values = [Value](repeating: zero, count: count)
        }
        let index = block
        let isLent = source != nil
        guard values.count == count, kept.use({ isLent ? loom_model_holds($0, index, values, values.count * MemoryLayout<Value>.stride, count) : handed($0, index, &values) }) else {
            throw ModelPreviewPayloadError.malformed
        }
        block += 1
        return values
    }

    mutating func floats() throws -> [Float] {
        try values(0, lent: LoomWireBytes.floats) { loom_gltf_floats($0, $1, &$2, $2.count) }
    }

    mutating func indices() throws -> [UInt32] {
        try values(0, lent: LoomWireBytes.words32) { loom_gltf_indices($0, $1, &$2, $2.count) }
    }

    mutating func joints() throws -> [UInt16] {
        try values(0, lent: LoomWireBytes.words16) { loom_gltf_joints($0, $1, &$2, $2.count) }
    }

    mutating func bytes() throws -> [UInt8] {
        try values(0, lent: { [UInt8]($0[$1]) }) { loom_gltf_colors($0, $1, &$2, $2.count) }
    }

    mutating func material() throws -> ModelPreviewPayload.Material {
        let color = SIMD4(try float(), try float(), try float(), try float())
        let metalness = try float()
        let roughness = try float()
        let texture = try index()
        guard let lighting = ModelPreviewPayload.Lighting(rawValue: try word()) else {
            throw ModelPreviewPayloadError.malformed
        }
        let isDoubleSided = try word() != 0
        let name = try name()
        let mode = try word()
        let cutoff = try float()
        guard let wrap = ModelPreviewPayload.Wrap(code: try word()) else {
            throw ModelPreviewPayloadError.malformed
        }
        let glow = SIMD3(try float(), try float(), try float())
        let glowTexture = try index()
        guard let glowWrap = ModelPreviewPayload.Wrap(code: try word()) else {
            throw ModelPreviewPayloadError.malformed
        }
        return ModelPreviewPayload.Material(
            color: color, metalness: metalness, roughness: roughness, texture: texture, lighting: lighting, isDoubleSided: isDoubleSided, name: name,
            coverage: mode == 0 ? .opaque : (mode == 1 ? .mask(cutoff: cutoff) : .blend), wrap: wrap,
            emission: ModelPreviewPayload.Emission(color: glow, texture: glowTexture, wrap: glowWrap),
            normalTexture: try index(), normalScale: try float(), finishTexture: try index()
        )
    }

    mutating func mesh() throws -> ModelPreviewPayload.Mesh {
        let material = try index()
        let name = try name()
        let positions = try floats()
        let normals = try floats()
        let texcoords = try floats()
        let jointIndices = try joints()
        let jointWeights = try floats()
        let cards = try floats()
        let colors = try bytes()
        let targetCount = try count()
        let morphWeights = targetCount > 0 ? try floats() : []
        let morphTargets = try list(targetCount) { ModelPreviewPayload.MorphTarget(positions: try $0.floats(), normals: try $0.floats()) }
        return ModelPreviewPayload.Mesh(
            positions: positions,
            normals: normals,
            texcoords: texcoords,
            indices: try indices(),
            material: material,
            jointIndices: jointIndices,
            jointWeights: jointWeights,
            name: name,
            cards: cards,
            colors: colors,
            morphTargets: morphTargets,
            morphWeights: morphWeights
        )
    }

    mutating func joint() throws -> ModelPreviewPayload.Joint {
        let name = try name()
        let parentIndex = try index()
        let floats = try list(26) { try $0.float() }
        let invBind = simd_float4x4(columns: (
            SIMD4(floats[10], floats[11], floats[12], floats[13]),
            SIMD4(floats[14], floats[15], floats[16], floats[17]),
            SIMD4(floats[18], floats[19], floats[20], floats[21]),
            SIMD4(floats[22], floats[23], floats[24], floats[25])
        ))
        return ModelPreviewPayload.Joint(
            name: name,
            parentIndex: parentIndex,
            bindTranslation: SIMD3(floats[0], floats[1], floats[2]),
            bindRotation: SIMD4(floats[3], floats[4], floats[5], floats[6]),
            bindScale: SIMD3(floats[7], floats[8], floats[9]),
            inverseBindMatrix: invBind
        )
    }

    mutating func clip() throws -> ModelPreviewPayload.AnimationClip {
        let name = try name()
        let duration = try float()
        let trackCount = try count()
        let eventCount = try count()
        let tracks = try list(trackCount) {
            ModelPreviewPayload.AnimationTrack(jointIndex: try $0.word(), times: try $0.floats(), translations: try $0.floats(), rotations: try $0.floats(), scales: try $0.floats())
        }
        let events = try list(eventCount) { ModelPreviewPayload.AnimationEvent(time: try $0.float(), name: try $0.name()) }
        return ModelPreviewPayload.AnimationClip(name: name, duration: duration, tracks: tracks, events: events)
    }
}

struct ModelPreviewWriter {
    private(set) var data = Data()

    mutating func u32(_ value: UInt32) {
        LoomWireBytes.append(value, to: &data)
    }

    mutating func bytes(_ value: Data) {
        data.append(value)
    }

    mutating func string(_ value: String) {
        let utf8 = value.utf8
        u32(UInt32(utf8.count))
        data.append(contentsOf: utf8)
    }

    mutating func u16s(_ values: [UInt16]) {
        LoomWireBytes.appendWords(values, to: &data)
    }

    mutating func floats(_ values: [Float]) {
        LoomWireBytes.appendWords(values, to: &data)
    }

    mutating func indices(_ values: [UInt32]) {
        LoomWireBytes.appendWords(values, to: &data)
    }
}

private extension ModelPreviewWriter {
    mutating func surface(_ material: ModelPreviewPayload.Material) {
        let (mode, cutoff): (UInt32, Float) = switch material.coverage {
        case .opaque: (0, 0)
        case let .mask(cutoff): (1, cutoff)
        case .blend: (2, 0)
        }
        u32(mode)
        u32(cutoff.bitPattern)
        u32(material.wrap.code)
        let glow = material.emission
        floats([glow.color.x, glow.color.y, glow.color.z])
        u32(UInt32(bitPattern: glow.texture))
        u32(glow.wrap.code)
    }
}
