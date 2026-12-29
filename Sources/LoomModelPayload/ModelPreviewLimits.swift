import Foundation

public struct ModelPreviewLimits: Equatable {
    public static let pluginExtensions: Set<String> = ["usdz", "obj", "glb", "gltf"]

    public var maxFileSize: Int64
    public var maxMeshes: Int
    public var maxMaterials: Int
    public var maxTextures: Int
    public var maxVertices: Int
    public var maxTriangles: Int
    public var maxTextureDimension: Int
    public var maxTextureBytes: Int
    public var maxPayloadBytes: Int = 128 * 1024 * 1024
    public var maxJoints: Int = 256
    public var maxAnimationClips: Int = 64
    public var maxKeyframesPerTrack: Int = 16_384
    public var maxTotalKeyframes: Int = 500_000
    public var maxEventsPerClip: Int = 256
    public var maxNameBytes: Int = 256
    public var maxAnimationDuration: Float = 3600

    public static let standard = ModelPreviewLimits(
        maxFileSize: 64 * 1024 * 1024,
        maxMeshes: 4096,
        maxMaterials: 1024,
        maxTextures: 32,
        maxVertices: 1_500_000,
        maxTriangles: 2_000_000,
        maxTextureDimension: 1024,
        maxTextureBytes: 48 * 1024 * 1024,
        maxPayloadBytes: 128 * 1024 * 1024,
        maxJoints: 256,
        maxAnimationClips: 64,
        maxKeyframesPerTrack: 16_384,
        maxTotalKeyframes: 500_000,
        maxEventsPerClip: 256,
        maxNameBytes: 256,
        maxAnimationDuration: 3600
    )

    public static let plugin = ModelPreviewLimits(
        maxFileSize: 4 * 1024 * 1024,
        maxMeshes: 256,
        maxMaterials: 128,
        maxTextures: 8,
        maxVertices: 100_000,
        maxTriangles: 150_000,
        maxTextureDimension: 512,
        maxTextureBytes: 8 * 1024 * 1024,
        maxPayloadBytes: 16 * 1024 * 1024,
        maxJoints: 128,
        maxAnimationClips: 64,
        maxKeyframesPerTrack: 4096,
        maxTotalKeyframes: 65_536,
        maxEventsPerClip: 64,
        maxNameBytes: 128,
        maxAnimationDuration: 600
    )

    public static let untrusted = ModelPreviewLimits(
        maxFileSize: 2 * 1024 * 1024,
        maxMeshes: 64,
        maxMaterials: 32,
        maxTextures: 4,
        maxVertices: 25_000,
        maxTriangles: 35_000,
        maxTextureDimension: 256,
        maxTextureBytes: 4 * 1024 * 1024,
        maxPayloadBytes: 8 * 1024 * 1024,
        maxJoints: 64,
        maxAnimationClips: 16,
        maxKeyframesPerTrack: 2048,
        maxTotalKeyframes: 16_384,
        maxEventsPerClip: 32,
        maxNameBytes: 128,
        maxAnimationDuration: 300
    )

    package var words: [UInt64] {
        [UInt64(clamping: maxFileSize), UInt64(clamping: maxMeshes), UInt64(clamping: maxMaterials),
         UInt64(clamping: maxTextures), UInt64(clamping: maxVertices), UInt64(clamping: maxTriangles),
         UInt64(clamping: maxTextureDimension), UInt64(clamping: maxTextureBytes), UInt64(clamping: maxPayloadBytes),
         UInt64(clamping: maxJoints), UInt64(clamping: maxAnimationClips), UInt64(clamping: maxKeyframesPerTrack),
         UInt64(clamping: maxTotalKeyframes), UInt64(clamping: maxEventsPerClip), UInt64(clamping: maxNameBytes),
         UInt64(maxAnimationDuration.bitPattern)]
    }
}
