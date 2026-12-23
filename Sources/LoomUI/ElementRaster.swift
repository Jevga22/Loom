import LoomCore
import LoomGeometry

public enum LoomRaster {
    static func capture(size: CGSize, scale: CGFloat, flipped: Bool, pixelLimit: Int = LoomRuntimeLimits.bitmapPixels, render: (CGContext) -> Void) -> CGImage? {
        guard let pixels = LoomRuntimeLimits.bitmap(width: size.width, height: size.height, scale: scale),
              let rect = LoomRasterPolicy.captureRect(pixelWidth: pixels.width, pixelHeight: pixels.height, limit: pixelLimit) else { return nil }
        return image(in: rect, scale: 1, flipped: flipped, space: LoomRasterSpace.sRGB) { context in
            context.scaleBy(x: scale, y: scale)
            render(context)
        }
    }

    public static func image(in rect: CGRect, scale: CGFloat, flipped: Bool = true, space: CGColorSpace = CGColorSpaceCreateDeviceRGB(),
                             draw: (CGContext) -> Void) -> CGImage? {
        guard LoomRuntimeLimits.isSane(rect), scale > 0, space.model == .rgb,
              let pixels = LoomRuntimeLimits.bitmap(width: rect.size.width, height: rect.size.height, scale: scale),
              let context = CGContext(data: nil, width: pixels.width, height: pixels.height, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: space, bitmapInfo: LoomBitmap.bgra) else { return nil }
        context.scaleBy(x: scale, y: scale)
        if flipped {
            context.translateBy(x: 0, y: rect.height)
            context.scaleBy(x: 1, y: -1)
        }
        context.translateBy(x: -rect.minX, y: -rect.minY)
        draw(context)
        return context.makeImage()
    }
}

extension LoomView {
    public func renderedImage(of rect: CGRect, scale: CGFloat) -> CGImage? {
        guard let root = layer else { return nil }
        return LoomRaster.image(in: rect, scale: scale, flipped: isFlipped) { root.render(in: $0) }
    }

    public func renderedImage(ofElement id: String, scale: CGFloat) -> (image: CGImage, frame: CGRect)? {
        guard let element = element(id: id) else { return nil }
        let frame = rect(of: element)
        guard let image = renderedImage(of: frame, scale: scale) else { return nil }
        return (image, frame)
    }
}
