import Foundation
import LoomGeometry
#if canImport(CoreGraphics)

public typealias LoomColor = CGColor
public typealias LoomPixelImage = CGImage
public typealias LoomColorSpace = CGColorSpace
#else
public final class LoomColor: Hashable {
    public let red: CGFloat
    public let green: CGFloat
    public let blue: CGFloat
    public let alpha: CGFloat

    public init(red: CGFloat, green: CGFloat, blue: CGFloat, alpha: CGFloat = 1) {
        self.red = red
        self.green = green
        self.blue = blue
        self.alpha = alpha
    }

    public static let black = LoomColor(red: 0, green: 0, blue: 0)

    public static func == (lhs: LoomColor, rhs: LoomColor) -> Bool {
        lhs.red == rhs.red && lhs.green == rhs.green && lhs.blue == rhs.blue && lhs.alpha == rhs.alpha
    }

    public func hash(into hasher: inout Hasher) {
        hasher.combine(red)
        hasher.combine(green)
        hasher.combine(blue)
        hasher.combine(alpha)
    }
}

public final class LoomColorSpace {
    public static let sRGB = "kCGColorSpaceSRGB"
    public let name: String

    public init?(name: String) { self.name = name }
}

public final class LoomPixelImage {
    public let width: Int
    public let height: Int
    public let bytesPerRow: Int
    public let pixels: [UInt8]

    public init?(width: Int, height: Int, bytesPerRow: Int, pixels: [UInt8]) {
        guard width > 0, height > 0, bytesPerRow >= width * 4, pixels.count >= bytesPerRow * height else { return nil }
        self.width = width
        self.height = height
        self.bytesPerRow = bytesPerRow
        self.pixels = pixels
    }
}
#endif

public extension LoomPixelImage {
    var pixelSize: CGSize { CGSize(width: CGFloat(width), height: CGFloat(height)) }
    func pointSize(scale: CGFloat) -> CGSize {
        let divisor = scale > 0 ? scale : 1
        return CGSize(width: CGFloat(width) / divisor, height: CGFloat(height) / divisor)
    }
}

package extension LoomPixelImage {
    var rasterByteCount: Int { bytesPerRow * height }
}

extension LoomColor {
    #if canImport(AppKit) || !canImport(CoreGraphics)
    static var fallbackInk: LoomColor { .black }
    #else
    static let fallbackInk = LoomColor(srgbRed: 0, green: 0, blue: 0, alpha: 1)
    #endif
}
