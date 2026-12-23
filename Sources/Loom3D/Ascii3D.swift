import Foundation
import LoomCore
import LoomGeometry
import Metal
import LoomSIMD

public struct Ascii3DConfig: Equatable {
    public static let defaultRamp = " .:-=+*#%@"
    public static let defaultEdges = "|/-\\"
    public static let defaultWater = " .-~=≈"
    public static let defaultGrass = " .,;!|"
    public static let defaultStars = "·+*"
    public static let quietGlyphs = " .,"
    public static let maxRamp = 24
    public static let maxSet = 8
    public static let maxPalette = 16
    public static let cellWidth: ClosedRange<Float> = 4...32
    public static let cellHeight: ClosedRange<Float> = 6...48

    public var cell = SIMD2<Float>(6, 10)
    public var ramp = Ascii3DConfig.defaultRamp
    public var edges = true
    public var edgeGlyphs = Ascii3DConfig.defaultEdges
    public var water = Ascii3DConfig.defaultWater
    public var grass = Ascii3DConfig.defaultGrass
    public var stars: Float = 0
    public var palette: [UInt32] = []
    public var hueShift: Float = 0
    public var fog: SIMD2<Float>? = nil
    public var fogColor: UInt32? = nil
    public var background: UInt32? = nil
    public var horizon: UInt32? = nil
    public var shade: Float = 0.12
    public var exposure: Float = 1
    public var edgeThreshold: Float = 0.15
    public var glow: Float = 1
    public var vignette: Float = 0
    public var animate = true
    public var bold = false
    public var crisp = false
    public var levels = 0
    public var quiet: Float = 0
    public var outline: Float = 0
    public var outlineColor: UInt32? = nil
    public var focus: Float = 0.5
    public var groundDim: Float = 0
    public var aerial: Float = 0
    public var aerialRange: SIMD2<Float>? = nil

    public init() {}

    public init?(_ value: Value?) {
        guard let value else { return nil }
        if case .bool(false) = value { return nil }
        if case .null = value { return nil }
        guard case let .record(r) = value else {
            if value.isTruthy { self.init() } else { return nil }
            return
        }
        if let enabled = r["enabled"], !enabled.isTruthy { return nil }
        self.init()
        if let c = r["cell"] {
            if let list = c.asList, list.count == 2, let w = list[0].asDouble, let h = list[1].asDouble, w.isFinite, h.isFinite {
                cell = SIMD2(Float(w).clamped(Self.cellWidth), Float(h).clamped(Self.cellHeight))
            } else if let s = c.asDouble, s.isFinite {
                cell = SIMD2(Float(s).clamped(Self.cellWidth), (Float(s) * 5 / 3).clamped(Self.cellHeight))
            }
        }
        if let s = r["ramp"]?.asString, !s.isEmpty { ramp = String(s.prefix(Self.maxRamp)) }
        if let e = r["edges"] { edges = e.isTruthy }
        if let s = r["edgeGlyphs"]?.asString, s.count == 4 { edgeGlyphs = s }
        if let s = r["water"]?.asString, !s.isEmpty { water = String(s.prefix(Self.maxSet)) }
        if let s = r["grass"]?.asString, !s.isEmpty { grass = String(s.prefix(Self.maxSet)) }
        stars = Self.number(r["stars"], stars, 0...0.25)
        if let list = r["palette"]?.asList {
            palette = list.prefix(Self.maxPalette).map { Scene3DModel.color($0, 0xFFFF_FFFF) }
        }
        hueShift = Self.number(r["hueShift"], hueShift, 0...1)
        if let f = r["fog"]?.asList, f.count == 2, let near = f[0].asDouble, let far = f[1].asDouble, near.isFinite, far.isFinite {
            let n = Float(near).clamped(0...100_000)
            fog = SIMD2(n, max(n + 0.01, Float(far).clamped(0...100_000)))
        }
        if let c = r["fogColor"] { fogColor = Scene3DModel.color(c, 0xFF00_0000) }
        if let c = r["background"] { background = Scene3DModel.color(c, 0xFF00_0000) }
        if let c = r["horizon"] { horizon = Scene3DModel.color(c, 0xFF00_0000) }
        shade = Self.number(r["shade"], shade, 0...1)
        exposure = Self.number(r["exposure"], exposure, 0.05...8)
        edgeThreshold = Self.number(r["edgeThreshold"], edgeThreshold, 0.02...1)
        glow = Self.number(r["glow"], glow, 0...4)
        vignette = Self.number(r["vignette"], vignette, 0...1)
        if let a = r["animate"] { animate = a.isTruthy }
        if let b = r["bold"] { bold = b.isTruthy }
        if let c = r["crisp"] { crisp = c.isTruthy }
        if let l = r["levels"]?.asDouble, l.isFinite { levels = l < 2 ? 0 : Int(Float(l).clamped(2...64)) }
        quiet = Self.number(r["quiet"], quiet, 0...1)
        (outline, outlineColor) = Self.outline(r["outline"])
        focus = Self.number(r["focus"], focus, 0...1)
        groundDim = Self.number(r["groundDim"], groundDim, 0...1)
        aerial = Self.number(r["aerial"], aerial, 0...1)
        if let f = r["aerialRange"]?.asList, f.count == 2, let near = f[0].asDouble, let far = f[1].asDouble, near.isFinite, far.isFinite {
            let n = Float(near).clamped(0...100_000)
            aerialRange = SIMD2(n, max(n + 0.01, Float(far).clamped(0...100_000)))
        }
    }

    static func outline(_ v: Value?) -> (Float, UInt32?) {
        guard let v else { return (0, nil) }
        if case .bool(let on) = v { return (on ? 1 : 0, nil) }
        if let d = v.asDouble { return (d.isFinite ? Float(d).clamped(0...1) : 0, nil) }
        if v.asString != nil { return (1, Scene3DModel.color(v, 0xFFFF_FFFF)) }
        if let list = v.asList, list.count == 2, list[0].asString != nil {
            let strength = list[1].asDouble.map { $0.isFinite ? Float($0).clamped(0...1) : 1 } ?? 1
            return (strength, Scene3DModel.color(list[0], 0xFFFF_FFFF))
        }
        return (0, nil)
    }

    var asciiAerialRange: SIMD2<Float> { aerialRange ?? fog ?? SIMD2(12, 60) }

    static func number(_ v: Value?, _ fallback: Float, _ range: ClosedRange<Float>) -> Float {
        guard let d = v?.asDouble, d.isFinite else { return fallback }
        return Float(d).clamped(range)
    }
}

public enum AsciiNodeStyle: UInt8, CaseIterable {
    case standard = 0, water = 1, grass = 2, glow = 3, plain = 4, hero = 5, heroDetail = 6, standardDetail = 7

    public static let names: [String: AsciiNodeStyle] = ["standard": .standard, "none": .standard, "water": .water, "grass": .grass, "foliage": .grass, "glow": .glow, "plain": .plain, "hero": .hero]

    static func parse(_ v: Value?) -> UInt8 {
        guard let s = v?.asString else { return 0 }
        return names[s]?.rawValue ?? 0
    }
}

struct AsciiGlyphSet: Equatable {
    var ramp: [Character] = []
    var edges: [Character] = []
    var water: [Character] = []
    var grass: [Character] = []
    var stars: [Character] = []
    var quiet: [Character] = Array(Ascii3DConfig.quietGlyphs)

    var all: [Character] { ramp + edges + water + grass + stars + quiet }
    var edgeStart: Int { ramp.count }
    var waterStart: Int { ramp.count + edges.count }
    var grassStart: Int { waterStart + water.count }
    var starStart: Int { grassStart + grass.count }
    var quietStart: Int { starStart + stars.count }
}

struct GlyphFace3D {
    let font: LoomFont

    init(size: CGFloat, weight: LoomFontWeight, legacyBold: Bool) {
        if #available(macOS 10.15, *) {
            font = LoomFont.monospacedSystemFont(ofSize: size, weight: weight)
        } else {
            font = LoomFont.loomMonospaced(ofSize: size, weight: legacyBold ? .bold : .regular)
        }
    }

    private var lineHeight: CGFloat { font.lineAscent + font.lineDescent }

    func size(fittingWidth width: CGFloat, height: CGFloat) -> CGFloat {
        let size = font.pointSize
        let advance = font.advance(of: font.glyph(for: Array("M".utf16)) ?? 0)
        return max(1, min(width / max(0.4, advance / size), height / max(0.8, lineHeight / size)))
    }

    func baseline(height: CGFloat) -> CGFloat {
        ((height - font.lineAscent - font.lineDescent) / 2 + font.lineDescent).rounded()
    }

    func contains(_ character: Character) -> Bool {
        let units = Array(String(character).utf16)
        guard units.count == 1 else { return false }
        return character == " " || font.glyph(for: units) != nil
    }

    private func fallback(for text: String) -> LoomFont? {
        let font = font.substitute(for: text)
        if font.hasColorGlyphs { return nil }
        let name = font.fontName
        return name.contains("Emoji") || name == "LastResort" ? nil : font
    }

    func draw(_ character: Character, in slot: CGRect, baseline: CGFloat, maxWidth: CGFloat? = nil, fallback usesFallback: Bool = false, context: CGContext) {
        let text = String(character), units = Array(text.utf16)
        var face = font, found = font.glyph(for: units)
        if found == nil, usesFallback, let other = fallback(for: text) {
            face = other
            found = other.glyph(for: units)
        }
        guard let glyph = found else { return }
        var width = face.advance(of: glyph)
        if let maxWidth, width > maxWidth, width > 0 {
            face = face.scaled(by: maxWidth / width)
            width = face.advance(of: glyph)
        }
        face.draw(glyph, at: CGPoint(x: slot.minX + (slot.width - width) / 2, y: baseline), in: context)
    }
}

final class GlyphCanvas3D {
    let width: Int
    let height: Int
    let context: CGContext

    init?(width: Int, height: Int) {
        guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return nil }
        context.setShouldAntialias(true)
        context.setShouldSmoothFonts(false)
        self.width = width
        self.height = height
        self.context = context
    }

    func clear() {
        context.setFillColor(gray: 0, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        context.setFillColor(gray: 1, alpha: 1)
    }

    func pixels() -> [UInt8]? {
        guard let image = context.makeImage(), let data = image.dataProvider?.data as Data?,
              image.bytesPerRow >= width, data.count >= image.bytesPerRow * height else { return nil }
        var pixels: [UInt8] = []
        pixels.reserveCapacity(width * height)
        for y in 0 ..< height {
            let row = data.startIndex + y * image.bytesPerRow
            pixels.append(contentsOf: data[row ..< row + width])
        }
        return pixels
    }
}

final class AsciiGlyphAtlas {
    let texture: MTLTexture
    let glyphs: AsciiGlyphSet
    let slot: SIMD2<Int>
    let bytes: Int

    struct Key: Equatable {
        var slot: SIMD2<Int>
        var config: Ascii3DConfig
        var fontName: String
    }

    static func face(size: CGFloat, bold: Bool) -> GlyphFace3D {
        GlyphFace3D(size: size, weight: bold ? .semibold : .medium, legacyBold: bold)
    }

    static func glyphSet(_ config: Ascii3DConfig, face: GlyphFace3D) -> AsciiGlyphSet {
        func filtered(_ s: String, keepSpace: Bool) -> [Character] {
            var out: [Character] = []
            for c in s where face.contains(c) && !out.contains(c) { out.append(c) }
            if out.isEmpty && keepSpace { out = [" "] }
            return out
        }
        var set = AsciiGlyphSet()
        set.ramp = Array(filtered(config.ramp, keepSpace: true).prefix(Ascii3DConfig.maxRamp))
        set.edges = config.edgeGlyphs.map { face.contains($0) ? $0 : " " }
        if set.edges.count != 4 { set.edges = Array(Ascii3DConfig.defaultEdges) }
        set.water = Array(filtered(config.water, keepSpace: true).prefix(Ascii3DConfig.maxSet))
        set.grass = Array(filtered(config.grass, keepSpace: true).prefix(Ascii3DConfig.maxSet))
        set.stars = Array(filtered(Ascii3DConfig.defaultStars, keepSpace: true).prefix(4))
        return set
    }

    static func draw(slot: SIMD2<Int>, config: Ascii3DConfig) -> (glyphs: AsciiGlyphSet, pixels: [UInt8])? {
        guard slot.x >= 2, slot.y >= 2, slot.x <= 256, slot.y <= 256 else { return nil }
        let probe = AsciiGlyphAtlas.face(size: 10, bold: config.bold)
        let set = AsciiGlyphAtlas.glyphSet(config, face: probe)
        let characters = set.all
        guard !characters.isEmpty, characters.count <= 64 else { return nil }
        let face = AsciiGlyphAtlas.face(size: probe.size(fittingWidth: CGFloat(slot.x), height: CGFloat(slot.y)), bold: config.bold)
        let baseline = face.baseline(height: CGFloat(slot.y))
        guard let canvas = GlyphCanvas3D(width: slot.x * characters.count, height: slot.y) else { return nil }
        canvas.clear()
        let context = canvas.context
        context.setAllowsFontSubpixelPositioning(true)
        for (i, c) in characters.enumerated() where c != " " {
            let cell = CGRect(x: i * slot.x, y: 0, width: slot.x, height: slot.y)
            context.saveGState()
            context.clip(to: cell)
            face.draw(c, in: cell, baseline: baseline, context: context)
            context.restoreGState()
        }
        return canvas.pixels().map { (glyphs: set, pixels: $0) }
    }

    init?(device: MTLDevice, slot: SIMD2<Int>, config: Ascii3DConfig) {
        guard let (set, pixels) = Self.draw(slot: slot, config: config) else { return nil }
        let width = pixels.count / slot.y, height = slot.y
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .r8Unorm, width: width, height: height, mipmapped: false)
        descriptor.usage = .shaderRead
        descriptor.storageMode = .managed
        guard let texture = device.makeTexture(descriptor: descriptor) else { return nil }
        texture.replace(region: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0, withBytes: pixels, bytesPerRow: width)
        self.texture = texture
        self.glyphs = set
        self.slot = slot
        self.bytes = width * height
    }
}

final class GlyphAtlas3D {
    static let slot = SIMD2<Int>(40, 64)
    static let first: UInt8 = 33
    static let count = 94
    static let weights = 3
    static let ascii: [UInt32] = (0..<UInt32(count)).map { UInt32(first) + $0 }
    let texture: MTLTexture
    let sampler: MTLSamplerState
    let scalars: [UInt32]

    static func bytes(glyphs: Int) -> Int {
        let w = slot.x, h = slot.y
        var total = 0, lw = w, lh = h
        while true {
            total += lw * lh
            if lw == 1 && lh == 1 { break }
            lw = max(1, lw / 2)
            lh = max(1, lh / 2)
        }
        return total * glyphs * weights
    }

    static func face(size: CGFloat, weight: Int) -> GlyphFace3D {
        GlyphFace3D(size: size, weight: weight == 0 ? .medium : (weight == 1 ? .bold : .heavy), legacyBold: weight != 0)
    }

    static func draw(_ scalars: [UInt32]) -> [[UInt8]]? {
        guard let canvas = GlyphCanvas3D(width: slot.x, height: slot.y) else { return nil }
        let cell = CGRect(x: 0, y: 0, width: slot.x, height: slot.y)
        let size = Self.face(size: 10, weight: 0).size(fittingWidth: cell.width * 0.86, height: cell.height * 0.94)
        var slices: [[UInt8]] = []
        for weight in 0 ..< weights {
            let face = Self.face(size: size, weight: weight), baseline = face.baseline(height: cell.height)
            for scalar in scalars {
                canvas.clear()
                if let scalar = UnicodeScalar(scalar) {
                    face.draw(Character(scalar), in: cell, baseline: baseline, maxWidth: cell.width * 0.96, fallback: true, context: canvas.context)
                }
                guard let pixels = canvas.pixels() else { return nil }
                slices.append(pixels)
            }
        }
        return slices
    }

    convenience init?(device: MTLDevice) {
        self.init(device: device, scalars: Self.ascii)
    }

    init?(device: MTLDevice, scalars: [UInt32]) {
        guard !scalars.isEmpty, scalars.count <= Self.count + LoomGlyphScalars.maxPerScene else { return nil }
        self.scalars = scalars
        let glyphCount = scalars.count
        let w = Self.slot.x, h = Self.slot.y
        let levels = Int(log2(Double(max(w, h)))) + 1
        let d = MTLTextureDescriptor()
        d.textureType = .type2DArray
        d.pixelFormat = .r8Unorm
        d.width = w
        d.height = h
        d.arrayLength = glyphCount * Self.weights
        d.mipmapLevelCount = levels
        d.usage = .shaderRead
        d.storageMode = .managed
        guard let texture = device.makeTexture(descriptor: d) else { return nil }
        let s = MTLSamplerDescriptor()
        s.minFilter = .linear
        s.magFilter = .linear
        s.mipFilter = .linear
        s.maxAnisotropy = 4
        s.sAddressMode = .clampToEdge
        s.tAddressMode = .clampToEdge
        guard let sampler = device.makeSamplerState(descriptor: s) else { return nil }
        guard let slices = Self.draw(scalars) else { return nil }
        for (slice, drawn) in slices.enumerated() {
            var pixels = drawn
            var lw = w, lh = h
            for level in 0..<levels {
                texture.replace(region: MTLRegionMake2D(0, 0, lw, lh), mipmapLevel: level, slice: slice, withBytes: pixels, bytesPerRow: lw, bytesPerImage: lw * lh)
                guard level + 1 < levels else { break }
                let nw = max(1, lw / 2), nh = max(1, lh / 2)
                var next = [UInt8](repeating: 0, count: nw * nh)
                for y in 0..<nh {
                    for x in 0..<nw {
                        let x0 = min(lw - 1, x * 2), x1 = min(lw - 1, x * 2 + 1), y0 = min(lh - 1, y * 2), y1 = min(lh - 1, y * 2 + 1)
                        let sum = Int(pixels[y0 * lw + x0]) + Int(pixels[y0 * lw + x1]) + Int(pixels[y1 * lw + x0]) + Int(pixels[y1 * lw + x1])
                        next[y * nw + x] = UInt8((sum + 2) / 4)
                    }
                }
                pixels = next
                lw = nw
                lh = nh
            }
        }
        self.texture = texture
        self.sampler = sampler
    }
}

final class GrassBuffer3D {
    fileprivate var made: MTLBuffer?
}

extension GlyphGrass3D {
    func gpu(_ device: MTLDevice) -> MTLBuffer? {
        if let made = buffer.made { return made }
        guard !cards.isEmpty else { return nil }
        buffer.made = device.makeBuffer(bytes: cards, length: cards.count * MemoryLayout<GrassCard>.stride, options: .storageModeShared)
        return buffer.made
    }
}

final class AsciiPipelines {
    let dog: MTLRenderPipelineState
    let edge: MTLRenderPipelineState
    let cell: MTLRenderPipelineState
    let fine: MTLRenderPipelineState
    let compose: MTLRenderPipelineState
    let sampler: MTLSamplerState

    static func compile(_ device: MTLDevice) -> Result<MTLLibrary, Error> {
        Result { try device.makeLibrary(source: AsciiPipelines.source, options: nil) }
    }

    init?(device: MTLDevice) {
        let compiled = AsciiPipelines.compile(device)
        if case let .failure(error) = compiled { NSLog("Loom3D: the ASCII shaders don't compile, so ASCII scenes draw normally: %@", "\(error)") }
        guard case let .success(library) = compiled,
              let vertex = library.makeFunction(name: "loomAsciiVertex"),
              let dogFragment = library.makeFunction(name: "loomAsciiDog"),
              let edgeFragment = library.makeFunction(name: "loomAsciiEdge"),
              let cellFragment = library.makeFunction(name: "loomAsciiCell"),
              let fineFragment = library.makeFunction(name: "loomAsciiFine"),
              let composeFragment = library.makeFunction(name: "loomAsciiCompose") else { return nil }
        let dog = MTLRenderPipelineDescriptor()
        dog.vertexFunction = vertex
        dog.fragmentFunction = dogFragment
        dog.colorAttachments[0].pixelFormat = .r8Unorm
        let edge = MTLRenderPipelineDescriptor()
        edge.vertexFunction = vertex
        edge.fragmentFunction = edgeFragment
        edge.colorAttachments[0].pixelFormat = .r8Unorm
        let cell = MTLRenderPipelineDescriptor()
        cell.vertexFunction = vertex
        cell.fragmentFunction = cellFragment
        cell.colorAttachments[0].pixelFormat = .rgba8Unorm
        cell.colorAttachments[1].pixelFormat = .rgba8Unorm
        let fine = MTLRenderPipelineDescriptor()
        fine.vertexFunction = vertex
        fine.fragmentFunction = fineFragment
        fine.colorAttachments[0].pixelFormat = .rgba8Unorm
        fine.colorAttachments[1].pixelFormat = .rgba8Unorm
        let compose = MTLRenderPipelineDescriptor()
        compose.vertexFunction = vertex
        compose.fragmentFunction = composeFragment
        compose.colorAttachments[0].pixelFormat = .bgra8Unorm
        let s = MTLSamplerDescriptor()
        s.minFilter = .linear
        s.magFilter = .linear
        s.sAddressMode = .clampToEdge
        s.tAddressMode = .clampToEdge
        guard let d = try? device.makeRenderPipelineState(descriptor: dog),
              let e = try? device.makeRenderPipelineState(descriptor: edge),
              let c = try? device.makeRenderPipelineState(descriptor: cell),
              let f = try? device.makeRenderPipelineState(descriptor: fine),
              let p = try? device.makeRenderPipelineState(descriptor: compose),
              let sampler = device.makeSamplerState(descriptor: s) else { return nil }
        self.dog = d
        self.edge = e
        self.cell = c
        self.fine = f
        self.compose = p
        self.sampler = sampler
    }

    static let samplesX = 6
    static let samplesY = 8

    static let source = """
    #include <metal_stdlib>
    using namespace metal;

    struct AU {
        float4 grid; float4 target; float4 sets0; float4 sets1; float4 sets2;
        float4 tone; float4 fog; float4 fogColor; float4 background; float4 view; float4 horizon;
        float4 read0; float4 read1; float4 read2; float4 read3; float4 fineRects[8]; float4 nodeSets[8]; float4 nodeTints[8]; float4 palette[16];
    };

    constant int SX = \(samplesX);
    constant int SY = \(samplesY);

    vertex float4 loomAsciiVertex(uint vid [[vertex_id]]) {
        return float4(vid == 1 ? 3.0 : -1.0, vid == 2 ? 3.0 : -1.0, 0.0, 1.0);
    }

    static float3 toLinear(float3 c) { return pow(max(c, 0.0), 2.2); }
    static float3 toDisplay(float3 c) { return pow(max(c, 0.0), 1.0 / 2.2); }

    static float3 oklab(float3 c) {
        float l = 0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b;
        float m = 0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b;
        float s = 0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b;
        l = pow(max(l, 0.0), 1.0 / 3.0); m = pow(max(m, 0.0), 1.0 / 3.0); s = pow(max(s, 0.0), 1.0 / 3.0);
        return float3(0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
                      1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
                      0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s);
    }

    static float3 fromOklab(float3 L) {
        float l = L.x + 0.3963377774 * L.y + 0.2158037573 * L.z;
        float m = L.x - 0.1055613458 * L.y - 0.0638541728 * L.z;
        float s = L.x - 0.0894841775 * L.y - 1.2914855480 * L.z;
        l = l * l * l; m = m * m * m; s = s * s * s;
        return max(float3(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
                         -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
                         -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s), 0.0);
    }

    static float3 shiftHue(float3 lab, float k) {
        if (k <= 0.0) { return lab; }
        float t = clamp((lab.x - 0.5) * 2.4, -1.0, 1.0);
        float c = length(lab.yz) + abs(t) * k * 0.025;
        float h = atan2(lab.z, lab.y);
        float target = t > 0.0 ? 1.4835 : 4.6251;
        float d = target - h;
        d -= 6.2831853 * floor((d + 3.1415927) / 6.2831853);
        h += d * abs(t) * k * 0.55;
        return float3(lab.x, c * cos(h), c * sin(h));
    }

    static float hash12(float2 p) {
        float3 p3 = fract(float3(p.xyx) * 0.1031);
        p3 += dot(p3, p3.yzx + 33.33);
        return fract((p3.x + p3.y) * p3.z);
    }

    static float luma(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }

    static float3 quantize(float3 c, float levels) {
        if (levels < 1.5) { return c; }
        float steps = levels - 1.0;
        return floor(saturate(c) * steps + 0.5) / steps;
    }

    static int direction(float2 g) {
        float a = atan2(g.y, g.x);
        if (a < 0.0) { a += 3.1415927; }
        int bin = int(floor(a / 0.7853982 + 0.5)) % 4;
        return bin;
    }

    struct CellOut { float4 a [[color(0)]]; float4 b [[color(1)]]; };

    static uint2 clampTexel(int2 p, int2 size) { return uint2(clamp(p, int2(0), size - 1)); }

    fragment float loomAsciiDog(float4 pos [[position]], texture2d<float> scene [[texture(0)]]) {
        int2 p = int2(pos.xy);
        int2 size = int2(scene.get_width(), scene.get_height());
        const float w3[3] = {0.25, 0.5, 0.25};
        const float w5[5] = {0.0625, 0.25, 0.375, 0.25, 0.0625};
        float g1 = 0.0, g2 = 0.0;
        for (int b = -2; b <= 2; b++) {
            for (int a = -2; a <= 2; a++) {
                float l = luma(scene.read(clampTexel(p + int2(a, b), size)).rgb);
                g2 += w5[a + 2] * w5[b + 2] * l;
                if (abs(a) <= 1 && abs(b) <= 1) { g1 += w3[a + 1] * w3[b + 1] * l; }
            }
        }
        return (g1 - g2) > 0.004 ? 1.0 : 0.0;
    }

    fragment float loomAsciiEdge(float4 pos [[position]], texture2d<float> dog [[texture(0)]], depth2d<float> depth [[texture(1)]], texture2d<float> gbuf [[texture(2)]]) {
        int2 p = int2(pos.xy);
        int2 size = int2(dog.get_width(), dog.get_height());
        float d[3][3], f[3][3], e[3][3];
        for (int b = -1; b <= 1; b++) {
            for (int a = -1; a <= 1; a++) {
                uint2 t = clampTexel(p + int2(a, b), size);
                d[b + 1][a + 1] = depth.read(t);
                f[b + 1][a + 1] = gbuf.read(t).a;
                e[b + 1][a + 1] = dog.read(t).r;
            }
        }
        uint style = uint(gbuf.read(uint2(p)).g * 7.0 + 0.5);
        float2 gd = float2((d[0][2] + 2.0 * d[1][2] + d[2][2]) - (d[0][0] + 2.0 * d[1][0] + d[2][0]),
                           (d[2][0] + 2.0 * d[2][1] + d[2][2]) - (d[0][0] + 2.0 * d[0][1] + d[0][2]));
        float lap = abs(4.0 * d[1][1] - d[0][1] - d[2][1] - d[1][0] - d[1][2]);
        float near = max(min(min(1.0 - d[0][1], 1.0 - d[2][1]), min(min(1.0 - d[1][0], 1.0 - d[1][2]), 1.0 - d[1][1])), 1.0e-6);
        if (lap / near > 0.6 && length(gd) > 0.0) { return float(direction(gd) + 5) * 0.125; }
        float2 gf = float2((f[0][2] + 2.0 * f[1][2] + f[2][2]) - (f[0][0] + 2.0 * f[1][0] + f[2][0]),
                           (f[2][0] + 2.0 * f[2][1] + f[2][2]) - (f[0][0] + 2.0 * f[0][1] + f[0][2]));
        if (length(gf) > 0.55 && d[1][1] < 1.0) { return float(direction(gf) + 1) * 0.125; }
        if (style == 1u || style == 2u) { return 0.0; }
        float2 gl = float2((e[0][2] + 2.0 * e[1][2] + e[2][2]) - (e[0][0] + 2.0 * e[1][0] + e[2][0]),
                           (e[2][0] + 2.0 * e[2][1] + e[2][2]) - (e[0][0] + 2.0 * e[0][1] + e[0][2]));
        if (length(gl) > 1.5) { return float(direction(gl) + 1) * 0.125; }
        return 0.0;
    }

    static CellOut shadeCell(float2 cell, float2 grid, float2 cellPx, int sx, int sy, constant AU &u,
                             texture2d<float> scene, texture2d<float> gbuf, texture2d<float> edges, sampler ls, bool fineCell, thread float &fineShare) {
        float2 inv = 1.0 / u.target.xy;
        float2 sceneSize = float2(scene.get_width(), scene.get_height());
        int2 sceneMax = int2(sceneSize) - 1;
        float time = u.target.z;
        int samples = sx * sy;
        float3 sum = float3(0.0);
        float depthSum = 0.0;
        int sky = 0;
        int classes[8] = {0, 0, 0, 0, 0, 0, 0, 0};
        int votes[4] = {0, 0, 0, 0};
        int silhouette = 0;
        float fillSum = 0.0;
        float4 tintSum = float4(0.0);
        float lumSum = 0.0, lumSquares = 0.0;
        for (int j = 0; j < sy; j++) {
            for (int i = 0; i < sx; i++) {
                float2 at = (cell + (float2(i, j) + 0.5) / float2(sx, sy)) / grid * sceneSize;
                uint2 t = uint2(clamp(int2(at), int2(0), sceneMax));
                float4 c = scene.read(t);
                float4 g = gbuf.read(t);
                uint setIndex = min(uint(g.b * 15.0 + 0.5) >> 1, 7u);
                float4 node = u.nodeSets[setIndex];
                float4 tint = u.nodeTints[setIndex];
                tintSum += float4(tint.rgb * tint.a, tint.a);
                c.rgb *= node.x;
                fillSum += node.y;
                uint code = uint(edges.read(t).r * 8.0 + 0.5);
                if (code > 4u || (code > 0u && node.z < 0.5)) { votes[(code - 1u) & 3u] += 1; }
                if (code > 4u) { silhouette += 1; }
                sum += c.rgb;
                float l = luma(c.rgb);
                lumSum += l;
                lumSquares += l * l;
                if (g.r > 0.998) { sky += 1; } else { depthSum += g.r; }
                classes[clamp(int(g.g * 7.0 + 0.5), 0, 7)] += 1;
            }
        }
        fineShare = float(classes[6] + classes[7]) / float(samples);
        classes[5] += classes[6];
        classes[0] += classes[7];
        int cls = 0;
        for (int k = 1; k < 5; k++) { if (classes[k] > classes[cls]) { cls = k; } }
        bool isSky = sky * 2 > samples;
        if (!isSky && classes[5] * 4 >= samples) { cls = 5; }
        float meanLuma = lumSum / float(samples);
        float contrast = sqrt(max(lumSquares / float(samples) - meanLuma * meanLuma, 0.0));
        int best = 0;
        for (int k = 1; k < 4; k++) { if (votes[k] > votes[best]) { best = k; } }

        float3 avg = sum / float(samples);
        float depthCode = isSky ? 1.0 : depthSum / float(max(1, samples - sky));
        float distance = depthCode >= 0.999 ? 1.0e6 : 8.0 * depthCode / max(1.0 - depthCode, 1.0e-3);

        float halo = 0.0;
        float3 haloColor = float3(0.0);
        float haloWeight = 0.0;
        float2 origin = cell * cellPx;
        float2 center = origin + cellPx * 0.5;
        for (int k = 0; k < 12; k++) {
            float angle = float(k) * 0.5235988 + (k >= 6 ? 0.26 : 0.0);
            float radius = (k % 2 == 0 ? 1.6 : 3.4) * cellPx.y;
            float2 uv = (center + float2(cos(angle), sin(angle)) * radius) * inv;
            uint2 gt = uint2(clamp(uv * sceneSize, float2(0.0), sceneSize - 1.0));
            float m = float(uint(gbuf.read(gt).b * 15.0 + 0.5) & 1u);
            float w = k % 2 == 0 ? 1.0 : 0.6;
            halo += m * w;
            haloWeight += w;
            haloColor += scene.sample(ls, uv).rgb * m;
        }
        float glowAround = halo / haloWeight;
        haloColor = halo > 1.0e-3 ? haloColor / max(halo / 0.8, 1.0e-3) : float3(0.0);
        float haloStrength = u.tone.w * smoothstep(0.0, 0.5, glowAround);

        float3 lin = toLinear(avg) * u.tone.x;
        float3 haloLin = toLinear(min(haloColor, 1.0));
        lin += haloLin * haloStrength * 0.3;
        float3 lab = oklab(lin);
        float fogAmount = 0.0;
        if (u.fog.z > 0.5 && !isSky) {
            fogAmount = smoothstep(u.fog.x, u.fog.y, distance);
            lab = mix(lab, oklab(toLinear(u.fogColor.rgb)), fogAmount);
        }
        lab = shiftHue(lab, u.tone.z);
        float lightness = lab.x;
        float hash = hash12(cell);

        int rampCount = int(u.sets0.x);
        float level = saturate((lightness - 0.12) / 0.78);
        float quiet = u.read0.x, focus = u.read0.y, groundDim = u.read0.z;
        float far = (u.read0.w > 0.0 && !isSky) ? u.read0.w * smoothstep(u.read1.y, u.read1.z, distance) : 0.0;
        bool ground = cls == 2;
        int edgeVotes = votes[0] + votes[1] + votes[2] + votes[3];
        bool outlined = u.read1.x > 0.0 && !isSky && cls != 4 && float(silhouette) >= u.sets0.w * float(samples);
        float activity = contrast * 2.2 + float(edgeVotes) / float(samples);
        bool calm = quiet > 0.0 && !isSky && !outlined && ground && activity < mix(0.05, 0.22, quiet);
        level *= 1.0 - 0.5 * far;
        if (ground) { level *= 1.0 - 0.4 * groundDim; }
        if (cls == 5) { level = saturate(level + 0.2 * focus); }
        int glyph = min(int(level * float(rampCount)), rampCount - 1);

        float3 fgLab = lab;
        fgLab.x = min(1.0, lab.x * 1.12 + 0.1);
        fgLab.yz *= 1.2;
        float3 bgLin = toLinear(avg) * u.tone.x * u.tone.y + haloLin * haloStrength * 0.1;
        if (u.fog.z > 0.5 && !isSky) { bgLin = mix(bgLin, toLinear(u.fogColor.rgb) * u.tone.y, fogAmount); }
        if (ground || calm) {
            float dim = ground ? groundDim : groundDim * 0.6;
            fgLab.x *= 1.0 - 0.45 * dim;
            fgLab.yz *= 1.0 - 0.65 * dim;
            bgLin *= 1.0 - 0.5 * dim;
        }
        float fill = isSky ? 0.0 : fillSum / float(samples);
        if (fill > 0.0) { bgLin = mix(bgLin, toLinear(avg) * u.tone.x * 0.85, fill); }
        if (cls == 5) {
            fgLab.x = min(1.0, fgLab.x + 0.12 * focus);
            fgLab.yz *= 1.0 + 0.4 * focus;
            bgLin *= 1.0 + 0.8 * focus;
        }

        float animate = u.target.w;
        float plain = 0.0;
        bool edge = u.sets0.z > 0.5 && float(votes[best]) >= u.sets0.w * float(samples);
        if (isSky) {
            float down = saturate(cell.y / max(grid.y - 1.0, 1.0));
            bgLin = u.horizon.w > 0.5 ? mix(toLinear(u.background.rgb), toLinear(u.horizon.rgb), smoothstep(0.0, 0.55, down) * 0.85 + 0.15 * down)
                                      : toLinear(u.background.rgb) * mix(0.6, 1.5, down);
            glyph = 0;
            float starCount = u.sets2.y;
            if (u.sets2.z > 0.0 && starCount > 0.0 && hash < u.sets2.z) {
                float twinkle = animate > 0.5 ? 0.65 + 0.35 * sin(time * (1.3 + hash * 3.0) + hash * 40.0) : 1.0;
                glyph = int(u.sets2.x) + min(int(hash12(cell + 17.0) * starCount), int(starCount) - 1);
                fgLab = oklab(float3(0.86, 0.85, 0.80) * twinkle);
            }
            edge = false;
        } else if (cls == 1) {
            int count = int(u.sets1.y);
            float wave = animate > 0.5 ? sin(time * 1.9 + cell.x * 0.55 + cell.y * 1.35 + hash * 2.0) : 0.0;
            float shimmer = 0.88 + 0.18 * wave;
            float3 skyLab = oklab(toLinear(u.horizon.w > 0.5 ? mix(u.background.rgb, u.horizon.rgb, 0.6) : u.background.rgb * 1.4));
            float fresnel = 0.38 + 0.12 * wave;
            fgLab = mix(fgLab, float3(max(skyLab.x, fgLab.x), skyLab.yz), fresnel);
            bgLin = mix(bgLin, toLinear(fromOklab(skyLab)) * u.tone.y * 1.5, fresnel * 0.6);
            level = saturate(level + fresnel * 0.25);
            fgLab.x = min(1.0, fgLab.x * shimmer);
            int w = clamp(int(level * float(count) + wave * 0.9 + 0.35), 0, count - 1);
            glyph = int(u.sets1.x) + w;
            if (animate > 0.5 && lightness > 0.32 && hash12(cell + floor(time * 2.5 + hash * 7.0)) > 0.975) {
                glyph = int(u.sets2.x) + int(u.sets2.y) - 1;
                fgLab.x = 0.97;
            }
        } else if (cls == 2) {
            int count = int(u.sets1.w);
            float sway = animate > 0.5 ? sin(time * 1.3 + cell.x * 0.35 + hash * 6.2831) : 0.0;
            float band = animate > 0.5 ? sin(cell.x * 0.09 - time * 1.1 + cell.y * 0.05 + 0.8 * sin(time * 0.31 + cell.y * 0.13)) : -1.0;
            float patch = 0.5 + 0.5 * sin(cell.y * 0.19 - cell.x * 0.03 + time * 0.37);
            float gust = smoothstep(0.955, 0.995, band) * smoothstep(0.3, 0.75, patch);
            int g = clamp(int(level * float(count) + 0.3 * sway + (hash - 0.5) * 0.9), 0, count - 1);
            glyph = int(u.sets1.z) + g;
            if (gust > 0.4 && level > 0.12) { glyph = int(u.sets0.y) + 1; fgLab.x = min(1.0, fgLab.x + 0.07 * gust); }
        } else if (cls == 3) {
            glyph = rampCount - 1;
            fgLab.x = min(1.0, max(fgLab.x, 0.82));
            fgLab.yz *= 1.25;
            bgLin = toLinear(avg) * 0.55;
            edge = false;
        } else if (cls == 4) {
            plain = 1.0;
            edge = false;
        }
        if (calm) {
            int quietStart = int(u.read2.w);
            float density = mix(0.5, 0.07, quiet);
            bool gusting = cls == 2 && glyph == int(u.sets0.y) + 1;
            if (!gusting) {
                glyph = quietStart + (hash < density ? (hash12(cell + 5.0) < 0.6 ? 1 : 2) : 0);
                fgLab.x = mix(fgLab.x, oklab(bgLin).x + 0.16, 0.45 * quiet);
            }
            bgLin = mix(bgLin, toLinear(avg) * u.tone.x * max(u.tone.y, 0.1), 0.35 * quiet);
            edge = false;
        }
        if (edge) { glyph = int(u.sets0.y) + best; }
        float outlineStrength = 0.0;
        if (outlined) {
            int dir = 0;
            for (int k = 1; k < 4; k++) { if (votes[k] > votes[dir]) { dir = k; } }
            glyph = int(u.sets0.y) + dir;
            outlineStrength = u.read1.x;
            float3 ink = u.read1.w > 0.5 ? u.read2.xyz : float3(0.97, fgLab.yz * 0.45);
            fgLab = mix(fgLab, ink, outlineStrength);
            bgLin *= 1.0 - 0.6 * outlineStrength;
        }
        if (far > 0.0) {
            float3 bgFar = oklab(bgLin);
            bgFar.yz *= 1.0 - 0.75 * far;
            bgLin = fromOklab(bgFar);
            fgLab.yz *= 1.0 - 0.85 * far;
            fgLab.x = mix(fgLab.x, bgFar.x + 0.16, 0.55 * far);
        }

        if (!isSky && tintSum.w > 0.0) {
            fgLab = mix(fgLab, tintSum.rgb / tintSum.w, min(1.0, tintSum.w / float(samples)));
        }
        if (fineCell && !isSky && silhouette > 0 && plain < 0.5) {
            int dir = 0;
            for (int k = 1; k < 4; k++) { if (votes[k] > votes[dir]) { dir = k; } }
            glyph = int(u.sets0.y) + dir;
            fgLab = float3(max(fgLab.x, 0.93), fgLab.yz * 0.4);
        }
        int paletteCount = int(u.sets2.w);
        if (paletteCount > 0) {
            float bestDistance = 1.0e9;
            float3 pick = fgLab;
            for (int k = 0; k < 16; k++) {
                if (k >= paletteCount) { break; }
                float3 p = u.palette[k].xyz;
                float3 d = (p - fgLab) * float3(1.0, 1.6, 1.6);
                float dd = dot(d, d);
                if (dd < bestDistance) { bestDistance = dd; pick = p; }
            }
            fgLab = float3(mix(pick.x, fgLab.x, 0.35), pick.yz);
        }
        float3 bgLab = oklab(bgLin);
        if (!isSky && fill > 0.25 && bgLab.x > 0.55 && cls != 3) {
            fgLab.x = min(fgLab.x, bgLab.x - 0.3);
        } else if (!isSky && !(outlined && u.read1.w > 0.5)) {
            fgLab.x = max(fgLab.x, bgLab.x + 0.14);
        }
        CellOut o;
        o.a = float4(toDisplay(fromOklab(fgLab)), float(glyph) / 255.0);
        o.b = float4(toDisplay(bgLin), plain);
        return o;
    }

    fragment CellOut loomAsciiCell(float4 pos [[position]], constant AU &u [[buffer(0)]],
                                   texture2d<float> scene [[texture(0)]], texture2d<float> gbuf [[texture(1)]],
                                   texture2d<float> edges [[texture(2)]], sampler ls [[sampler(0)]]) {
        float2 cell = floor(pos.xy);
        float fineShare = 0.0;
        CellOut o = shadeCell(cell, u.grid.xy, u.grid.zw, SX, SY, u, scene, gbuf, edges, ls, false, fineShare);
        int rects = int(u.read3.y);
        bool inside = false;
        for (int i = 0; i < 8; i++) {
            if (i >= rects) { break; }
            float4 r = u.fineRects[i];
            if (cell.x >= r.x && cell.x < r.z && cell.y >= r.y && cell.y < r.w) { inside = true; break; }
        }
        if (inside && fineShare >= 0.5 && o.b.a < 0.75) { o.b.a = 0.5; }
        return o;
    }

    fragment CellOut loomAsciiFine(float4 pos [[position]], constant AU &u [[buffer(0)]],
                                   texture2d<float> scene [[texture(0)]], texture2d<float> gbuf [[texture(1)]],
                                   texture2d<float> edges [[texture(2)]], texture2d<float> parent [[texture(3)]], sampler ls [[sampler(0)]]) {
        float2 sub = floor(pos.xy);
        float level = max(u.read3.x, 1.0);
        float flag = parent.read(uint2(sub / level)).a;
        if (flag < 0.25 || flag > 0.75) {
            CellOut z;
            z.a = float4(0.0);
            z.b = float4(0.0);
            return z;
        }
        float fineShare = 0.0;
        int n = int(level);
        return shadeCell(sub, u.grid.xy * level, u.grid.zw / level, max(1, SX / n), max(1, SY / n), u, scene, gbuf, edges, ls, true, fineShare);
    }

    fragment float4 loomAsciiCompose(float4 pos [[position]], constant AU &u [[buffer(0)]],
                                     texture2d<float> cellA [[texture(0)]], texture2d<float> cellB [[texture(1)]],
                                     texture2d<float> atlas [[texture(2)]], texture2d<float> scene [[texture(3)]],
                                     texture2d<float> fineA [[texture(4)]], texture2d<float> fineB [[texture(5)]],
                                     texture2d<float> fineAtlas [[texture(6)]], texture2d<float> gbuf [[texture(7)]], sampler ls [[sampler(0)]]) {
        float2 p = pos.xy;
        uint2 cellSize = uint2(u.grid.zw);
        uint2 cell = uint2(p) / cellSize;
        float4 a = cellA.read(cell);
        float mode = cellB.read(cell).a;
        float3 color;
        if (mode > 0.75) {
            float2 gsize = float2(gbuf.get_width(), gbuf.get_height());
            uint2 gt = uint2(clamp(p / u.target.xy * gsize, float2(0.0), gsize - 1.0));
            color = scene.sample(ls, p / u.target.xy).rgb * u.nodeSets[min(uint(gbuf.read(gt).b * 15.0 + 0.5) >> 1, 7u)].x;
        } else if (mode > 0.25) {
            uint level = uint(max(u.read3.x, 1.0));
            uint2 halfCell = max(cellSize / level, uint2(1u));
            uint2 sub = min(uint2(p) / halfCell, cell * level + (level - 1u));
            float4 fa = fineA.read(sub);
            uint glyph = uint(fa.a * 255.0 + 0.5);
            uint2 local = min(uint2(p) - sub * halfCell, halfCell - 1u);
            float coverage = fineAtlas.read(uint2(glyph * halfCell.x + local.x, local.y)).r;
            color = mix(quantize(fineB.read(sub).rgb, u.read3.w), quantize(fa.rgb, u.read3.w), coverage);
        } else {
            bool crisp = u.read3.z > 0.5;
            float3 bg = crisp ? cellB.read(cell).rgb : cellB.sample(ls, p / (u.grid.zw * u.grid.xy)).rgb;
            uint glyph = uint(a.a * 255.0 + 0.5);
            uint2 local = uint2(p) - cell * cellSize;
            float coverage = atlas.read(uint2(glyph * cellSize.x + local.x, local.y)).r;
            color = mix(quantize(bg, u.read3.w), quantize(a.rgb, u.read3.w), coverage);
        }
        if (u.fog.w > 0.0) {
            float2 at = u.read3.z > 0.5 ? (float2(cell) + 0.5) * float2(cellSize) : p;
            float2 q = at / u.view.xy * 2.0 - 1.0;
            color *= 1.0 - u.fog.w * 0.45 * dot(q, q) * 0.5;
        }
        return float4(color, 1.0);
    }
    """
}

final class AsciiRenderer {
    let device: MTLDevice
    let pipelines: AsciiPipelines
    let memoryless: Bool
    private(set) var sceneColor: MTLTexture?
    private(set) var sceneG: MTLTexture?
    private(set) var sceneDepth: MTLTexture?
    private var dogTexture: MTLTexture?
    private var edgeTexture: MTLTexture?
    private var cellA: MTLTexture?
    private var cellB: MTLTexture?
    private var fineA: MTLTexture?
    private var fineB: MTLTexture?
    private var fineAtlas: AsciiGlyphAtlas?
    private var fineAtlasKey: (slot: SIMD2<Int>, config: Ascii3DConfig)?
    private(set) var fineCells = 0
    static let maxFineCells = 4096
    static let maxFineHeight: Float = 28
    private var atlas: AsciiGlyphAtlas?
    private var atlasKey: (slot: SIMD2<Int>, config: Ascii3DConfig)?
    let scenePass = MTLRenderPassDescriptor()
    let dogPass = MTLRenderPassDescriptor()
    let edgePass = MTLRenderPassDescriptor()
    let cellPass = MTLRenderPassDescriptor()
    let finePass = MTLRenderPassDescriptor()
    let composePass = MTLRenderPassDescriptor()
    private(set) var grid = SIMD2<Int>(0, 0)
    private(set) var cellPixels = SIMD2<Int>(0, 0)
    private(set) var sceneSize = SIMD2<Int>(0, 0)
    private(set) var textureBytes = 0
    var glyphs: AsciiGlyphSet? { atlas?.glyphs }

    static var pipelineCache: [ObjectIdentifier: AsciiPipelines] = [:]

    init?(metal: Metal3D) {
        let id = ObjectIdentifier(metal.device)
        if let cached = AsciiRenderer.pipelineCache[id] {
            pipelines = cached
        } else {
            guard let made = AsciiPipelines(device: metal.device) else { return nil }
            AsciiRenderer.pipelineCache[id] = made
            pipelines = made
        }
        device = metal.device
        memoryless = metal.memoryless
        scenePass.colorAttachments[0].loadAction = .clear
        scenePass.colorAttachments[0].storeAction = .store
        scenePass.colorAttachments[1].loadAction = .clear
        scenePass.colorAttachments[1].storeAction = .store
        scenePass.colorAttachments[1].clearColor = MTLClearColor(red: 1, green: 0, blue: 0, alpha: 0.5)
        scenePass.depthAttachment.loadAction = .clear
        scenePass.depthAttachment.storeAction = .store
        scenePass.depthAttachment.clearDepth = 1
        for p in [dogPass, edgePass, cellPass, composePass] {
            p.colorAttachments[0].loadAction = .dontCare
            p.colorAttachments[0].storeAction = .store
        }
        cellPass.colorAttachments[1].loadAction = .dontCare
        cellPass.colorAttachments[1].storeAction = .store
        for k in 0 ..< 2 {
            finePass.colorAttachments[k].loadAction = .clear
            finePass.colorAttachments[k].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
            finePass.colorAttachments[k].storeAction = .store
        }
    }

    static func cellPixels(_ config: Ascii3DConfig, scale: Float) -> SIMD2<Int> {
        SIMD2(max(2, Int((config.cell.x * scale).rounded())), max(2, Int((config.cell.y * scale).rounded())))
    }

    static let sceneBytesPerPixel = 14

    func prepare(drawable: SIMD2<Int>, scale: Float, config: Ascii3DConfig, budget: Int) -> Bool {
        guard drawable.x > 0, drawable.y > 0 else { return false }
        let cellPx = AsciiRenderer.cellPixels(config, scale: scale)
        let cols = (drawable.x + cellPx.x - 1) / cellPx.x, rows = (drawable.y + cellPx.y - 1) / cellPx.y
        var sw = cols * AsciiPipelines.samplesX, sh = rows * AsciiPipelines.samplesY
        let gridPixels = SIMD2(cols * cellPx.x, rows * cellPx.y)
        sw = min(sw, gridPixels.x)
        sh = min(sh, gridPixels.y)
        let perPixel = AsciiRenderer.sceneBytesPerPixel
        let cellBytes = cols * rows * 8
        let available = max(1 << 18, budget - cellBytes - 64 * cellPx.x * cellPx.y)
        if sw * sh * perPixel > available {
            let k = (Double(available) / Double(sw * sh * perPixel)).squareRoot()
            sw = max(cols, Int(Double(sw) * k))
            sh = max(rows, Int(Double(sh) * k))
        }
        sw = min(sw, 16_384)
        sh = min(sh, 16_384)
        if grid != SIMD2(cols, rows) {
            grid = SIMD2(cols, rows)
            cellA = makeTexture(.rgba8Unorm, cols, rows, usage: [.renderTarget, .shaderRead])
            cellB = makeTexture(.rgba8Unorm, cols, rows, usage: [.renderTarget, .shaderRead])
            fineA = nil
            fineB = nil
        }
        if sceneSize != SIMD2(sw, sh) || sceneColor == nil {
            sceneSize = SIMD2(sw, sh)
            sceneColor = makeTexture(.bgra8Unorm, sw, sh, usage: [.renderTarget, .shaderRead])
            sceneG = makeTexture(.rgba8Unorm, sw, sh, usage: [.renderTarget, .shaderRead])
            sceneDepth = makeTexture(.depth32Float, sw, sh, usage: [.renderTarget, .shaderRead])
            dogTexture = makeTexture(.r8Unorm, sw, sh, usage: [.renderTarget, .shaderRead])
            edgeTexture = makeTexture(.r8Unorm, sw, sh, usage: [.renderTarget, .shaderRead])
        }
        cellPixels = cellPx
        if atlas == nil || atlasKey?.slot != cellPx || atlasKey?.config.glyphKey != config.glyphKey {
            atlas = AsciiGlyphAtlas(device: device, slot: cellPx, config: config)
            atlasKey = (cellPx, config)
        }
        textureBytes = sw * sh * perPixel + cellBytes + (atlas?.bytes ?? 0) + (fineA != nil ? cellBytes * 4 + (fineAtlas?.bytes ?? 0) : 0)
        return sceneColor != nil && sceneG != nil && sceneDepth != nil && dogTexture != nil && edgeTexture != nil && cellA != nil && cellB != nil && atlas != nil
    }

    private func makeTexture(_ format: MTLPixelFormat, _ w: Int, _ h: Int, usage: MTLTextureUsage, storage: MTLStorageMode = .private) -> MTLTexture? {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: format, width: max(1, w), height: max(1, h), mipmapped: false)
        d.usage = usage
        d.storageMode = storage
        return device.makeTexture(descriptor: d)
    }

    var gridPixels: SIMD2<Int> { grid &* cellPixels }

    func projection(view: SIMD2<Int>) -> M4 {
        let sx = Float(view.x) / Float(max(1, gridPixels.x)), sy = Float(view.y) / Float(max(1, gridPixels.y))
        var m = M4(diagonal: F4(sx, sy, 1, 1))
        m.columns.3 = F4(sx - 1, 1 - sy, 0, 1)
        return m
    }

    func configureScenePass(clear: MTLClearColor) -> MTLRenderPassDescriptor {
        scenePass.colorAttachments[0].texture = sceneColor
        scenePass.colorAttachments[0].clearColor = MTLClearColor(red: clear.red, green: clear.green, blue: clear.blue, alpha: 1)
        scenePass.colorAttachments[1].texture = sceneG
        scenePass.depthAttachment.texture = sceneDepth
        return scenePass
    }

    static let maxFineRects = 8

    func fineCellRects(_ rects: [SIMD4<Float>], target: SIMD2<Int>) -> [SIMD4<Float>] {
        guard !rects.isEmpty, cellPixels.x >= 4, cellPixels.y >= 4, grid.x > 0, grid.y > 0 else { return [] }
        let cols = Float(grid.x), rows = Float(grid.y)
        let scale = SIMD2<Float>(Float(target.x) / Float(cellPixels.x), Float(target.y) / Float(cellPixels.y))
        var out: [SIMD4<Float>] = []
        var area: Float = 0
        for r in rects.prefix(32) {
            guard r.x.isFinite, r.y.isFinite, r.z.isFinite, r.w.isFinite, r.z > r.x, r.w > r.y else { continue }
            let height = (r.w - r.y) * scale.y
            guard height > 0, height <= Self.maxFineHeight else { continue }
            let lo = SIMD2(r.x, r.y) * scale - 1, hi = SIMD2(r.z, r.w) * scale + 1
            let x0 = max(0, lo.x.rounded(.down)), y0 = max(0, lo.y.rounded(.down))
            let x1 = min(cols, hi.x.rounded(.up)), y1 = min(rows, hi.y.rounded(.up))
            guard x1 > x0, y1 > y0 else { continue }
            let next = (x1 - x0) * (y1 - y0)
            guard area + next <= Float(Self.maxFineCells), out.count < Self.maxFineRects else { continue }
            area += next
            out.append(SIMD4(x0, y0, x1, y1))
        }
        return out
    }

    func uniforms(_ config: Ascii3DConfig, background: UInt32, fogColor: UInt32, time: Float, target: SIMD2<Int>, fine: [SIMD4<Float>] = [], fineLevel: Int = 1, nodeSets: [F4] = [], nodeTints: [F4] = []) -> [F4] {
        guard let set = atlas?.glyphs else { return [] }
        let samples = Float(AsciiPipelines.samplesX * AsciiPipelines.samplesY)
        let bg = Scene3DModel.rgb(config.background ?? background)
        let fog = Scene3DModel.rgb(config.fogColor ?? fogColor)
        var u: [F4] = [
            F4(Float(grid.x), Float(grid.y), Float(cellPixels.x), Float(cellPixels.y)),
            F4(Float(gridPixels.x), Float(gridPixels.y), config.animate ? time : 0, config.animate ? 1 : 0),
            F4(Float(set.ramp.count), Float(set.edgeStart), config.edges ? 1 : 0, ceil(config.edgeThreshold * samples) / samples),
            F4(Float(set.waterStart), Float(set.water.count), Float(set.grassStart), Float(set.grass.count)),
            F4(Float(set.starStart), Float(set.stars.count), config.stars, Float(min(config.palette.count, Ascii3DConfig.maxPalette))),
            F4(config.exposure, config.shade, config.hueShift, config.glow),
            F4(config.fog?.x ?? 0, config.fog?.y ?? 0, config.fog == nil ? 0 : 1, config.vignette),
            F4(fog, 0),
            F4(bg, 0),
            F4(Float(target.x), Float(target.y), 0, 0),
            F4(Scene3DModel.rgb(config.horizon ?? background), config.horizon == nil ? 0 : 1),
            F4(config.quiet, config.focus, config.groundDim, config.aerial),
            F4(config.outline, config.asciiAerialRange.x, config.asciiAerialRange.y, config.outlineColor == nil ? 0 : 1),
            F4(config.outlineColor.map { AsciiColor.oklab(Scene3DModel.rgb($0)) } ?? .zero, Float(set.quietStart)),
            F4(Float(fine.isEmpty ? 1 : fineLevel), Float(min(fine.count, Self.maxFineRects)), config.crisp ? 1 : 0, Float(config.levels)),
        ]
        let rects = fine.prefix(Self.maxFineRects)
        u.append(contentsOf: rects)
        u.append(contentsOf: Array(repeating: F4.zero, count: Self.maxFineRects - rects.count))
        let sets = nodeSets.prefix(AsciiNodeSets.capacity)
        u.append(contentsOf: sets)
        u.append(contentsOf: Array(repeating: AsciiNodeSets.defaults, count: AsciiNodeSets.capacity - sets.count))
        let tints = nodeTints.prefix(AsciiNodeSets.capacity)
        u.append(contentsOf: tints)
        u.append(contentsOf: Array(repeating: F4.zero, count: AsciiNodeSets.capacity - tints.count))
        for c in config.palette.prefix(Ascii3DConfig.maxPalette) { u.append(F4(AsciiColor.oklab(Scene3DModel.rgb(c)), 0)) }
        while u.count < AsciiRenderer.uniformCount { u.append(.zero) }
        return u
    }

    static let uniformCount = 15 + AsciiRenderer.maxFineRects + AsciiNodeSets.capacity * 2 + Ascii3DConfig.maxPalette

    func encode(_ commands: MTLCommandBuffer, target: MTLTexture, config: Ascii3DConfig, background: UInt32, fogColor: UInt32, time: Float, fineRects: [SIMD4<Float>] = [], fineLevel: Int = 2, nodeSets: [F4] = [], nodeTints: [F4] = []) -> Int {
        guard let sceneColor, let sceneG, let sceneDepth, let dogTexture, let edgeTexture, let cellA, let cellB, let atlas else { return 0 }
        let level = max(2, min(4, fineLevel))
        var fine = fineCellRects(fineRects, target: SIMD2(target.width, target.height))
        if !fine.isEmpty {
            if fineA == nil || fineB == nil || fineA?.width != grid.x * level || fineA?.height != grid.y * level {
                fineA = makeTexture(.rgba8Unorm, grid.x * level, grid.y * level, usage: [.renderTarget, .shaderRead])
                fineB = makeTexture(.rgba8Unorm, grid.x * level, grid.y * level, usage: [.renderTarget, .shaderRead])
            }
            let slot = SIMD2(max(2, cellPixels.x / level), max(2, cellPixels.y / level))
            if fineAtlas == nil || fineAtlasKey?.slot != slot || fineAtlasKey?.config.glyphKey != config.glyphKey {
                fineAtlas = AsciiGlyphAtlas(device: device, slot: slot, config: config)
                fineAtlasKey = (slot, config)
            }
            if fineA == nil || fineB == nil || fineAtlas == nil { fine = [] }
        }
        fineCells = fine.reduce(0) { $0 + Int(($1.z - $1.x) * ($1.w - $1.y)) }
        let u = uniforms(config, background: background, fogColor: fogColor, time: time, target: SIMD2(target.width, target.height), fine: fine, fineLevel: level, nodeSets: nodeSets, nodeTints: nodeTints)
        guard u.count == AsciiRenderer.uniformCount else { return 0 }
        let length = u.count * MemoryLayout<F4>.stride
        var calls = 0
        let findsEdges = config.edges || config.outline > 0
        if findsEdges {
            dogPass.colorAttachments[0].texture = dogTexture
            if let enc = commands.makeRenderCommandEncoder(descriptor: dogPass) {
                enc.setRenderPipelineState(pipelines.dog)
                enc.setFragmentTexture(sceneColor, index: 0)
                enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
                enc.endEncoding()
                calls += 1
            }
        }
        edgePass.colorAttachments[0].texture = edgeTexture
        edgePass.colorAttachments[0].loadAction = findsEdges ? .dontCare : .clear
        edgePass.colorAttachments[0].clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        if let enc = commands.makeRenderCommandEncoder(descriptor: edgePass) {
            if findsEdges {
                enc.setRenderPipelineState(pipelines.edge)
                enc.setFragmentTexture(dogTexture, index: 0)
                enc.setFragmentTexture(sceneDepth, index: 1)
                enc.setFragmentTexture(sceneG, index: 2)
                enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
                calls += 1
            }
            enc.endEncoding()
        }
        cellPass.colorAttachments[0].texture = cellA
        cellPass.colorAttachments[1].texture = cellB
        if let enc = commands.makeRenderCommandEncoder(descriptor: cellPass) {
            enc.setRenderPipelineState(pipelines.cell)
            enc.setFragmentBytes(u, length: length, index: 0)
            enc.setFragmentTexture(sceneColor, index: 0)
            enc.setFragmentTexture(sceneG, index: 1)
            enc.setFragmentTexture(edgeTexture, index: 2)
            enc.setFragmentSamplerState(pipelines.sampler, index: 0)
            enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            enc.endEncoding()
            calls += 1
        }
        if !fine.isEmpty, let fineA, let fineB {
            finePass.colorAttachments[0].texture = fineA
            finePass.colorAttachments[1].texture = fineB
            if let enc = commands.makeRenderCommandEncoder(descriptor: finePass) {
                let lo = fine.reduce(SIMD2<Float>(repeating: .greatestFiniteMagnitude)) { simd_min($0, SIMD2($1.x, $1.y)) }
                let hi = fine.reduce(SIMD2<Float>(repeating: 0)) { simd_max($0, SIMD2($1.z, $1.w)) }
                let x = Int(lo.x) * level, y = Int(lo.y) * level
                let w = min(Int(hi.x) * level, fineA.width) - x, h = min(Int(hi.y) * level, fineA.height) - y
                if w > 0, h > 0 {
                    enc.setScissorRect(MTLScissorRect(x: x, y: y, width: w, height: h))
                    enc.setRenderPipelineState(pipelines.fine)
                    enc.setFragmentBytes(u, length: length, index: 0)
                    enc.setFragmentTexture(sceneColor, index: 0)
                    enc.setFragmentTexture(sceneG, index: 1)
                    enc.setFragmentTexture(edgeTexture, index: 2)
                    enc.setFragmentTexture(cellB, index: 3)
                    enc.setFragmentSamplerState(pipelines.sampler, index: 0)
                    enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
                    calls += 1
                }
                enc.endEncoding()
            }
        }
        composePass.colorAttachments[0].texture = target
        if let enc = commands.makeRenderCommandEncoder(descriptor: composePass) {
            enc.setRenderPipelineState(pipelines.compose)
            enc.setFragmentBytes(u, length: length, index: 0)
            enc.setFragmentTexture(cellA, index: 0)
            enc.setFragmentTexture(cellB, index: 1)
            enc.setFragmentTexture(atlas.texture, index: 2)
            enc.setFragmentTexture(sceneColor, index: 3)
            enc.setFragmentTexture(fineA ?? cellA, index: 4)
            enc.setFragmentTexture(fineB ?? cellB, index: 5)
            enc.setFragmentTexture(fineAtlas?.texture ?? atlas.texture, index: 6)
            enc.setFragmentTexture(sceneG, index: 7)
            enc.setFragmentSamplerState(pipelines.sampler, index: 0)
            enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            enc.endEncoding()
            calls += 1
        }
        return calls
    }
}

extension Ascii3DConfig {
    struct GlyphKey: Equatable {
        var ramp: String
        var edgeGlyphs: String
        var water: String
        var grass: String
        var bold: Bool
    }

    var glyphKey: GlyphKey { GlyphKey(ramp: ramp, edgeGlyphs: edgeGlyphs, water: water, grass: grass, bold: bold) }

    var animatesWithoutNodes: Bool { animate && stars > 0 }
}

enum AsciiColor {
    static func linear(_ c: Float) -> Float { pow(max(c, 0), 2.2) }

    static func oklab(_ rgb: F3) -> F3 {
        let r = linear(rgb.x), g = linear(rgb.y), b = linear(rgb.z)
        let l = cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
        let m = cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
        let s = cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
        return F3(0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
                  1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
                  0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s)
    }
}
