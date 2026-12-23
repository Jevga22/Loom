import LoomGeometry
import Foundation
import LoomCore

extension LoomSoftwarePasses {
    static let queue = DispatchQueue(label: "loom.shader.software", qos: .userInitiated)

    static func accepts(_ value: Value, name: String) -> Bool {
        guard name == "identity", case let .record(fields) = value else { return false }
        guard fields["textures"] == nil || fields["textures"] == .null,
              fields["instances"] == nil || fields["instances"] == .null,
              fields["fill"]?.isTruthy != true, fields["animated"]?.isTruthy != true,
              case let .list(passes)? = fields["passes"], !passes.isEmpty else { return false }
        return passes.allSatisfy { pass in
            guard case let .record(pass) = pass else { return false }
            return pass["blur"] != nil && pass["shader"] == nil
        }
    }

    static func supports(name: String, passes: [LoomShaderPass]) -> Bool {
        name == "identity" && !passes.isEmpty && passes.allSatisfy { $0.name == nil }
    }

    static func bitmap(_ image: CGImage) -> Bitmap? {
        let width = image.width, height = image.height
        guard width > 0, height > 0, width <= maxPixels / height else { return nil }
        let rowBytes = width * 4
        let readable = image.bitsPerComponent == 8 && image.bitsPerPixel == 32 && image.bytesPerRow >= rowBytes
            && image.alphaInfo == .premultipliedLast && image.bitmapInfo.intersection(.byteOrderMask).isEmpty
        let source: CGImage
        if readable {
            source = image
        } else {
            guard let ctx = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: rowBytes,
                                      space: LoomRasterSpace.sRGB, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
            ctx.setBlendMode(.copy)
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            guard let drawn = ctx.makeImage() else { return nil }
            source = drawn
        }
        guard let data = source.dataProvider?.data as Data? else { return nil }
        return bitmap(bytes: [UInt8](data), width: width, height: height, stride: source.bytesPerRow)
    }

    static func image(_ bitmap: Bitmap) -> CGImage? {
        guard let provider = CGDataProvider(data: Data(rgbaBytes(bitmap)) as CFData) else { return nil }
        return CGImage(width: bitmap.width, height: bitmap.height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: bitmap.width * 4,
                       space: LoomRasterSpace.sRGB, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                       provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }

    static func apply(_ passes: [LoomShaderPass], to image: CGImage, size: CGSize, scale: CGFloat) -> CGImage? {
        let largest = passes.map { max($0.radius, $0.radiusY) }.max() ?? 0
        let factor = downscaleFactor(largestRadius: largest, width: image.width, height: image.height, scale: scale)
        guard let reduced = factor == 1 ? image : downscale(image, width: image.width / factor, height: image.height / factor),
              var bitmap = bitmap(reduced) else { return nil }
        for pass in passes {
            guard pass.name == nil else { return nil }
            blur(&bitmap, pass: pass, size: size, scale: scale)
        }
        return self.image(bitmap)
    }

    static func downscale(_ image: CGImage, width: Int, height: Int) -> CGImage? {
        guard let ctx = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                  space: LoomRasterSpace.sRGB, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        ctx.interpolationQuality = .high
        ctx.setBlendMode(.copy)
        ctx.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        return ctx.makeImage()
    }

    static func blur(_ bitmap: inout Bitmap, pass: LoomShaderPass, size: CGSize, scale: CGFloat) {
        let within = LoomShaderChainPlan.normalizedWithin(pass.within, size: size)
        blur(&bitmap, radius: pass.radius, radiusY: pass.radiusY, within: within, extendsEdges: pass.extendsEdges,
             linearLight: pass.linearLight, size: size, scale: scale)
    }
}

final class LoomSoftwarePassWork {
    private let lock = NSLock()
    private var latest = 0

    func next() -> Int {
        lock.lock()
        defer { lock.unlock() }
        latest += 1
        return latest
    }

    func isLatest(_ generation: Int) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return latest == generation
    }
}
