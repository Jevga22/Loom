import CLoomBridge
import LoomBridge

package enum LoomPortablePNG {
    package static func encodeRGBA(width: Int, height: Int, pixels: [UInt8]) -> [UInt8]? {
        try? loom_picture_png(LoomPictureRows(width: width, height: height, stride: 0), true, pixels, pixels.count).bytes()
    }
}
