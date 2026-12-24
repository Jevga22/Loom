enum GLTFBC7 {
    private struct Bits {
        let bytes: [UInt8]
        var position: Int

        mutating func read(_ count: Int) -> Int {
            let byte = position >> 3, shift = position & 7
            position += count
            var value = Int(bytes[byte]) >> shift
            if shift + count > 8 { value |= Int(bytes[byte + 1]) << (8 - shift) }
            return value & ((1 << count) - 1)
        }

        mutating func weight(_ width: Int, anchor: Bool) -> Int {
            let index = read(anchor ? width - 1 : width)
            let maximum = (1 << width) - 1
            return (index * 64 + maximum / 2) / maximum
        }
    }

    private enum PBits { case none, pair, endpoint }

    private typealias Mode = (subsets: Int, partition: Int, rgb: Int, alpha: Int, pBits: PBits, primary: Int, secondary: Int)
    private static let modes: [Mode] = [
        (3, 4, 4, 0, .endpoint, 3, 0),
        (2, 6, 6, 0, .pair, 3, 0),
        (3, 6, 5, 0, .none, 2, 0),
        (2, 6, 7, 0, .endpoint, 2, 0),
        (1, 0, 5, 6, .none, 2, 3),
        (1, 0, 7, 8, .none, 2, 2),
        (1, 0, 7, 7, .endpoint, 4, 0),
        (2, 6, 5, 5, .endpoint, 2, 0)
    ]

    private typealias Partition = (subsets: UInt32, anchors: UInt16)
    private static let two: [Partition] = [
        (0x50505050, 0x8001), (0x40404040, 0x8001), (0x54545454, 0x8001), (0x54505040, 0x8001),
        (0x50404000, 0x8001), (0x55545450, 0x8001), (0x55545040, 0x8001), (0x54504000, 0x8001),
        (0x50400000, 0x8001), (0x55555450, 0x8001), (0x55544000, 0x8001), (0x54400000, 0x8001),
        (0x55555440, 0x8001), (0x55550000, 0x8001), (0x55555500, 0x8001), (0x55000000, 0x8001),
        (0x55150100, 0x8001), (0x00004054, 0x0005), (0x15010000, 0x0101), (0x00405054, 0x0005),
        (0x00004050, 0x0005), (0x15050100, 0x0101), (0x05010000, 0x0101), (0x40505054, 0x8001),
        (0x00404050, 0x0005), (0x05010100, 0x0101), (0x14141414, 0x0005), (0x05141450, 0x0005),
        (0x01155440, 0x0101), (0x00555500, 0x0101), (0x15014054, 0x0005), (0x05414150, 0x0005),
        (0x44444444, 0x8001), (0x55005500, 0x8001), (0x11441144, 0x0041), (0x05055050, 0x0101),
        (0x05500550, 0x0005), (0x11114444, 0x0101), (0x41144114, 0x8001), (0x44111144, 0x8001),
        (0x15055054, 0x0005), (0x01055040, 0x0101), (0x05041050, 0x0005), (0x05455150, 0x0005),
        (0x14414114, 0x0005), (0x50050550, 0x8001), (0x41411414, 0x8001), (0x00141400, 0x0041),
        (0x00041504, 0x0041), (0x00105410, 0x0005), (0x10541000, 0x0041), (0x04150400, 0x0101),
        (0x50410514, 0x8001), (0x41051450, 0x8001), (0x05415014, 0x0005), (0x14054150, 0x0005),
        (0x41050514, 0x8001), (0x41505014, 0x8001), (0x40011554, 0x8001), (0x54150140, 0x8001),
        (0x50505500, 0x8001), (0x00555050, 0x0005), (0x15151010, 0x0005), (0x54540404, 0x8001)
    ]
    private static let three: [Partition] = [
        (0xaa685050, 0x8009), (0x6a5a5040, 0x0109), (0x5a5a4200, 0x8101), (0x5450a0a8, 0x8009),
        (0xa5a50000, 0x8101), (0xa0a05050, 0x8009), (0x5555a0a0, 0x8009), (0x5a5a5050, 0x8101),
        (0xaa550000, 0x8101), (0xaa555500, 0x8101), (0xaaaa5500, 0x8041), (0x90909090, 0x8041),
        (0x94949494, 0x8041), (0xa4a4a4a4, 0x8021), (0xa9a59450, 0x8009), (0x2a0a4250, 0x0109),
        (0xa5945040, 0x8009), (0x0a425054, 0x0109), (0xa5a5a500, 0x8101), (0x55a0a0a0, 0x8009),
        (0xa8a85454, 0x8009), (0x6a6a4040, 0x0109), (0xa4a45000, 0x8041), (0x1a1a0500, 0x0501),
        (0x0050a4a4, 0x0029), (0xaaa59090, 0x8101), (0x14696914, 0x0141), (0x69691400, 0x0441),
        (0xa08585a0, 0x8101), (0xaa821414, 0x8021), (0x50a4a450, 0x8401), (0x6a5a0200, 0x8101),
        (0xa9a58000, 0x8101), (0x5090a0a8, 0x8009), (0xa8a09050, 0x8009), (0x24242424, 0x0421),
        (0x00aa5500, 0x0441), (0x24924924, 0x0501), (0x24499224, 0x0301), (0x50a50a50, 0x8401),
        (0x500aa550, 0x8041), (0xaaaa4444, 0x8009), (0x66660000, 0x8101), (0xa5a0a5a0, 0x8021),
        (0x50a050a0, 0x8009), (0x69286928, 0x8041), (0x44aaaa44, 0x8041), (0x66666600, 0x8101),
        (0xaa444444, 0x8009), (0x54a854a8, 0x8009), (0x95809580, 0x8021), (0x96969600, 0x8021),
        (0xa85454a8, 0x8021), (0x80959580, 0x8101), (0xaa141414, 0x8021), (0x96960000, 0x8401),
        (0xaaaa1414, 0x8021), (0xa05050a0, 0x8401), (0xa0a5a5a0, 0x8101), (0x96000000, 0xa001),
        (0x40804080, 0x8009), (0xa9a8a9a8, 0x9001), (0xaaaaaa44, 0x8009), (0x2a4a5254, 0x0109)
    ]

    private static func endpoints(_ mode: Mode, _ bits: inout Bits) -> SIMD32<UInt8> {
        let count = mode.subsets * 2, channels = mode.alpha == 0 ? 3 : 4
        var values = SIMD32<UInt8>(repeating: 255)
        for c in 0..<channels {
            let width = c == 3 ? mode.alpha : mode.rgb
            for e in 0..<count { values[e * 4 + c] = UInt8(bits.read(width)) }
        }
        let extra = mode.pBits == .none ? 0 : 1
        var p = 0
        for e in 0..<count {
            if mode.pBits == .endpoint || (mode.pBits == .pair && e % 2 == 0) { p = bits.read(1) }
            for c in 0..<channels {
                let width = (c == 3 ? mode.alpha : mode.rgb) + extra
                let value = (Int(values[e * 4 + c]) << extra) | p
                values[e * 4 + c] = UInt8((value << (8 - width)) | (value >> (2 * width - 8)))
            }
        }
        return values
    }

    static func decode(_ bytes: [UInt8], at offset: Int, into pixels: inout [UInt32], start: Int, stride: Int) -> Bool {
        guard offset >= 0, offset <= bytes.count - 16 else { return false }
        let index = bytes[offset].trailingZeroBitCount
        guard index < modes.count else { return false }
        var bits = Bits(bytes: bytes, position: offset * 8 + index + 1)
        let mode = modes[index]
        let partition: Partition
        switch mode.subsets {
        case 2: partition = two[bits.read(mode.partition)]
        case 3: partition = three[bits.read(mode.partition)]
        default: partition = (0, 1)
        }
        let rotation = mode.secondary == 0 ? 0 : bits.read(2)
        let swapWeights = index == 4 && bits.read(1) != 0
        var channels = SIMD4(0, 1, 2, 3)
        if rotation != 0 {
            channels[rotation - 1] = 3
            channels[3] = rotation - 1
        }
        let colors = endpoints(mode, &bits)
        var primary = SIMD16<UInt8>()
        for i in 0..<16 {
            primary[i] = UInt8(bits.weight(mode.primary, anchor: partition.anchors >> i & 1 != 0))
        }
        for i in 0..<16 {
            let base = Int(partition.subsets >> (i * 2) & 3) * 8
            let first = Int(primary[i])
            let second = mode.secondary == 0 ? first : bits.weight(mode.secondary, anchor: i == 0)
            var color: UInt32 = 0
            for c in 0..<4 {
                let weight = (c == 3) != swapWeights ? second : first
                let a = Int(colors[base + c]), b = Int(colors[base + c + 4])
                let value = (a * (64 - weight) + b * weight + 32) >> 6
                color |= UInt32(value) << (channels[c] * 8)
            }
            pixels[start + (i / 4) * stride + i % 4] = color
        }
        return true
    }
}
