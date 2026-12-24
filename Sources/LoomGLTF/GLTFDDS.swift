struct GLTFDDS: GLTFBlockRows {
    static let identifier: [UInt8] = [0x44, 0x44, 0x53, 0x20]

    private enum Format {
        case bc1, bc2, bc3, bc4, bc5, bc7

        var size: Int { self == .bc1 || self == .bc4 ? 8 : 16 }

        init?(fourCC: String) {
            switch fourCC {
            case "DXT1": self = .bc1
            case "DXT3": self = .bc2
            case "DXT5": self = .bc3
            case "ATI1", "BC4U": self = .bc4
            case "ATI2", "BC5U": self = .bc5
            default: return nil
            }
        }

        init?(dxgi: Int) {
            switch dxgi {
            case 71, 72: self = .bc1
            case 74, 75: self = .bc2
            case 77, 78: self = .bc3
            case 80: self = .bc4
            case 83: self = .bc5
            case 98, 99: self = .bc7
            default: return nil
            }
        }
    }

    private let bytes: [UInt8]
    private let format: Format
    private let columns: Int
    private var offset: Int

    static func rgba(_ bytes: [UInt8], maxSourcePixels: Int, maxDimension: Int = .max, keepsAlpha: Bool = true) -> GLTFPNG.Image? {
        func word(_ at: Int) -> Int { GLTFWebP.number(bytes, at, 4) }
        guard bytes.count >= 128, bytes.starts(with: identifier), word(4) == 124,
              word(76) == 32, word(80) & 4 != 0, word(112) & 0x20FE00 == 0,
              word(8) & 0x800000 == 0, word(24) <= 1, maxDimension > 0 else { return nil }
        let width = word(16), height = word(12), levels = max(1, word(28))
        guard (1...16384).contains(width), (1...16384).contains(height),
              levels <= Int.bitWidth - max(width, height).leadingZeroBitCount else { return nil }
        let fourCC = String(decoding: bytes[84..<88], as: UTF8.self)
        let format: Format, opaque: Bool
        var cursor = 128
        if fourCC == "DX10" {
            guard bytes.count >= 148, word(132) == 3, word(136) & 4 == 0, word(140) == 1,
                  let dxgi = Format(dxgi: word(128)) else { return nil }
            let alpha = word(144) & 7
            guard alpha == 0 || alpha == 1 || alpha == 3 else { return nil }
            format = dxgi
            opaque = alpha == 3
            cursor += 20
        } else {
            guard let legacy = Format(fourCC: fourCC) else { return nil }
            format = legacy
            opaque = false
        }
        var selected = (width: width, height: height, start: cursor)
        for level in 0..<levels {
            let w = max(1, width >> level), h = max(1, height >> level)
            let length = ((w + 3) / 4) * ((h + 3) / 4) * format.size
            guard length <= bytes.count - cursor else { return nil }
            if max(w, h) >= maxDimension { selected = (w, h, cursor) }
            cursor += length
        }
        guard selected.width * selected.height <= maxSourcePixels else { return nil }
        let blocks = Self(bytes: bytes, format: format, columns: (selected.width + 3) / 4, offset: selected.start)
        return blocks.image(width: selected.width, height: selected.height, maxDimension: maxDimension, keepsAlpha: keepsAlpha && !opaque)
    }

    mutating func next(_ pixels: inout [UInt32]) -> Bool {
        let stride = columns * 4
        guard bytes.count - offset >= columns * format.size, pixels.count >= stride * 4 else { return false }
        for column in 0..<columns {
            let start = column * 4
            switch format {
            case .bc7:
                guard GLTFBC7.decode(bytes, at: offset, into: &pixels, start: start, stride: stride) else { return false }
            case .bc4, .bc5:
                let red = channel(at: offset)
                let green = format == .bc5 ? channel(at: offset + 8) : .zero
                for i in 0..<16 {
                    pixels[start + (i / 4) * stride + i % 4] = red[i] | green[i] << 8 | 0xFF00_0000
                }
            case .bc1, .bc2, .bc3:
                let color = offset + format.size - 8
                let palette = colors(at: color)
                let indices = GLTFWebP.number(bytes, color + 4, 4)
                var alpha = SIMD16<UInt32>(repeating: 255)
                if format == .bc2 {
                    for i in 0..<16 { alpha[i] = UInt32(bytes[offset + i / 2] >> ((i % 2) * 4) & 15) * 17 }
                } else if format == .bc3 {
                    alpha = channel(at: offset)
                }
                for i in 0..<16 {
                    let rgba = palette[indices >> (2 * i) & 3]
                    pixels[start + (i / 4) * stride + i % 4] = rgba & (0x00FF_FFFF | alpha[i] << 24)
                }
            }
            offset += format.size
        }
        return true
    }

    private func colors(at start: Int) -> SIMD4<UInt32> {
        let a = GLTFWebP.number(bytes, start, 2), b = GLTFWebP.number(bytes, start + 2, 2)
        let transparent = format == .bc1 && a <= b
        var palette = SIMD4<UInt32>(repeating: 0xFF00_0000)
        if transparent { palette[3] = 0 }
        for channel in 0..<3 {
            let shift = channel == 0 ? 11 : channel == 1 ? 5 : 0
            let width = channel == 1 ? 6 : 5
            func expand(_ color: Int) -> UInt32 {
                let value = color >> shift & ((1 << width) - 1)
                return UInt32((value << (8 - width)) | (value >> (2 * width - 8)))
            }
            let x = expand(a), y = expand(b), bits = channel * 8
            palette[0] |= x << bits
            palette[1] |= y << bits
            if transparent {
                palette[2] |= ((x + y) / 2) << bits
            } else {
                palette[2] |= ((2 * x + y) / 3) << bits
                palette[3] |= ((x + 2 * y) / 3) << bits
            }
        }
        return palette
    }

    private func channel(at start: Int) -> SIMD16<UInt32> {
        let a = UInt32(bytes[start]), b = UInt32(bytes[start + 1])
        var ramp = SIMD8<UInt32>(a, b, 0, 0, 0, 0, 0, 255)
        let steps: UInt32 = a > b ? 7 : 5
        for i in 1..<steps { ramp[Int(i) + 1] = ((steps - i) * a + i * b) / steps }
        let indices = GLTFWebP.number(bytes, start + 2, 6)
        var result = SIMD16<UInt32>()
        for i in 0..<16 { result[i] = ramp[indices >> (i * 3) & 7] }
        return result
    }
}
