import CLoomBridge
import Foundation
import LoomBridge
import LoomModelPayload

public enum GLTFError: Error, Equatable {
    case notGLTF
    case malformed(String)
    case limitExceeded(String)
    case unsupported(String)
}

public struct GLTFImportOptions {
    public var limits: ModelPreviewLimits
    public var maxJSONBytes: Int
    public var maxJSONDepth: Int
    public var maxNodes: Int
    public var maxAccessors: Int
    public var maxBufferViews: Int
    public var maxBuffers: Int
    public var maxImages: Int
    public var maxAnimations: Int
    public var maxChannels: Int
    public var maxNodeDepth: Int
    public var maxMorphTargets: Int
    public var maxMorphBytes: Int
    public var maxBufferBytes: Int
    public var maxImageBytes: Int
    public var maxSourceImagePixels: Int
    public var maxReadComponents: Int
    public var resolveURI: ((String) -> Data?)?

    public init(limits: ModelPreviewLimits, resolveURI: ((String) -> Data?)? = nil) {
        self.limits = limits
        let file = Int(clamping: limits.maxFileSize)
        maxJSONBytes = min(16 << 20, max(4096, file))
        maxJSONDepth = 48
        maxNodes = min(65_536, max(1024, limits.maxMeshes * 8))
        maxAccessors = min(65_536, max(1024, limits.maxMeshes * 16))
        maxBufferViews = maxAccessors
        maxBuffers = 64
        maxImages = max(8, limits.maxTextures * 4)
        maxAnimations = max(1, limits.maxAnimationClips)
        maxChannels = min(65_536, max(256, limits.maxJoints * limits.maxAnimationClips * 3))
        maxNodeDepth = 256
        maxMorphTargets = 64
        maxMorphBytes = limits.maxPayloadBytes / 2
        maxBufferBytes = max(4096, file * 2)
        maxImageBytes = max(4096, file)
        maxSourceImagePixels = 64 << 20
        maxReadComponents = max(1 << 16, limits.maxPayloadBytes)
        self.resolveURI = resolveURI
    }

    public static let standard = GLTFImportOptions(limits: .standard)
    public static let plugin = GLTFImportOptions(limits: .plugin)
    public static let untrusted = GLTFImportOptions(limits: .untrusted)

    var words: [UInt64] {
        limits.words + [
         UInt64(clamping: maxJSONBytes), UInt64(clamping: min(maxJSONDepth, 128)), UInt64(clamping: maxNodes), UInt64(clamping: maxAccessors),
         UInt64(clamping: maxBufferViews), UInt64(clamping: maxBuffers), UInt64(clamping: maxImages), UInt64(clamping: maxAnimations),
         UInt64(clamping: maxChannels), UInt64(clamping: maxNodeDepth), UInt64(clamping: maxMorphTargets), UInt64(clamping: maxMorphBytes),
         UInt64(clamping: maxBufferBytes), UInt64(clamping: maxImageBytes), UInt64(clamping: maxSourceImagePixels),
         UInt64(clamping: maxReadComponents), resolveURI == nil ? 0 : 1]
    }
}

public enum GLTFImporter {
    public static func isGLB(_ data: Data) -> Bool {
        data.count >= 12 && data.prefix(4).elementsEqual([0x67, 0x6C, 0x54, 0x46])
    }

    public static func payload(from data: Data, options: GLTFImportOptions = .standard) throws -> Data {
        guard Int64(data.count) <= options.limits.maxFileSize else {
            throw GLTFError.limitExceeded("file is larger than \(options.limits.maxFileSize) bytes")
        }
        var model = [UInt8](data)
        let words = options.words
        var files: [UInt8] = []
        var given: Set<[UInt8]> = []
        while true {
            let answer = loom_gltf_read(model, model.count, words, words.count, files, files.count)
            if options.resolveURI == nil { model = [] }
            guard let bytes = try? answer.bytes(), let tag = bytes.last else {
                throw GLTFError.malformed("model cannot be read")
            }
            let rest = bytes.dropLast()
            if tag == 0 {
                let end = rest.count - 8
                let start = end - Int(number(rest[end...]))
                for name in names(rest[start..<end]) { _ = options.resolveURI?(name) }
                return Data(rest[..<start])
            }
            let text = tag < 5 ? String(decoding: rest, as: UTF8.self) : ""
            switch tag {
            case 1: throw GLTFError.notGLTF
            case 2: throw GLTFError.malformed(text)
            case 3: throw GLTFError.limitExceeded(text)
            case 4: throw GLTFError.unsupported(text)
            default: try load(rest, with: options, into: &files, given: &given)
            }
        }
    }

    private static func number(_ bytes: ArraySlice<UInt8>) -> UInt64 {
        bytes.reversed().reduce(0) { $0 << 8 | UInt64($1) }
    }

    private static func names(_ listed: ArraySlice<UInt8>) -> [String] {
        var rest = listed, names: [String] = []
        while rest.count >= 8 {
            let length = Int(number(rest.prefix(8)))
            names.append(String(decoding: rest.dropFirst(8).prefix(length), as: UTF8.self))
            rest = rest.dropFirst(8 + length)
        }
        return names
    }

    static func load(_ listed: ArraySlice<UInt8>, with options: GLTFImportOptions, into files: inout [UInt8], given: inout Set<[UInt8]>) throws {
        let largest = max(options.maxBufferBytes, options.maxImageBytes)
        guard names(listed).contains(where: { !given.contains([UInt8]($0.utf8)) }) else { throw GLTFError.malformed("model cannot be read") }
        for name in names(listed) {
            given.insert([UInt8](name.utf8))
            let found = options.resolveURI?(name)
            guard found.map({ $0.count <= largest }) ?? true else {
                throw GLTFError.limitExceeded("external resource is larger than \(largest) bytes")
            }
            append(UInt64(name.utf8.count), to: &files)
            files.append(contentsOf: name.utf8)
            files.append(found == nil ? 0 : 1)
            append(UInt64(found?.count ?? 0), to: &files)
            if let found { files.append(contentsOf: found) }
            if found == nil, !name.contains("%") { break }
        }
    }

    private static func append(_ value: UInt64, to bytes: inout [UInt8]) {
        for shift in stride(from: 0, to: 64, by: 8) { bytes.append(UInt8(truncatingIfNeeded: value >> shift)) }
    }
}
