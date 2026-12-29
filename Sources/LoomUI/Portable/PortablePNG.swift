import CLoomBridge
import LoomBridge
import LoomWireBytes

package enum LoomPortablePNG {
    package static func crc32(_ bytes: [UInt8], start: Int = 0, count: Int? = nil) -> UInt32 {
        let length = count ?? (bytes.count - start)
        guard start >= 0, length >= 0, start <= bytes.count - length else { return 0 }
        return LoomInflater.crc32(bytes, start ..< start + length)
    }

    package static func adler32(_ bytes: [UInt8]) -> UInt32 {
        LoomInflater.adler32(bytes)
    }

    package static func encodeRGBA(width: Int, height: Int, pixels: [UInt8]) -> [UInt8]? {
        try? loom_picture_png(LoomPictureRows(width: width, height: height, stride: 0), true, pixels, pixels.count).bytes()
    }
}
