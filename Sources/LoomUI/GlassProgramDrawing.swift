import LoomGeometry
import LoomCore

extension GlassProgramOutline {
    init?(_ path: CGPath, rect: CGRect, scale: Double) {
        guard #available(macOS 10.14, *) else { return nil }
        var steps: [MetalGlassPathSDF.Step] = []
        path.applyWithBlock { element in
            let e = element.pointee
            func p(_ i: Int) -> [Double] { [Double(e.points[i].x), Double(e.points[i].y)] }
            switch e.type {
            case .moveToPoint: steps.append(.move(p(0)))
            case .addLineToPoint: steps.append(.line(p(0)))
            case .addQuadCurveToPoint: steps.append(.quad(p(0), p(1)))
            case .addCurveToPoint: steps.append(.cubic(p(0), p(1), p(2)))
            case .closeSubpath: steps.append(.close)
            @unknown default: break
            }
        }
        let box = path.boundingBoxOfPath
        self.init(steps: steps, box: Self.list(box), rect: Self.list(rect)) { width, height in
            Self.coverage(path, rect: rect, scale: scale, width: width, height: height)
        }
    }

    static func list(_ r: CGRect) -> [Double] { [Double(r.minX), Double(r.minY), Double(r.width), Double(r.height)] }

    private static func coverage(_ path: CGPath, rect: CGRect, scale: Double, width: Int, height: Int) -> [UInt8]? {
        guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width, space: CGColorSpaceCreateDeviceGray(),
                                      bitmapInfo: CGImageAlphaInfo.alphaOnly.rawValue) else { return nil }
        context.setShouldAntialias(true)
        context.scaleBy(x: CGFloat(scale), y: CGFloat(scale))
        context.translateBy(x: -rect.minX, y: -rect.minY)
        context.addPath(path)
        context.setFillColor(gray: 1, alpha: 1)
        context.fillPath()
        return context.loomCoverage
    }
}

extension CGContext {
    var loomCoverage: [UInt8]? {
        guard bytesPerRow == width, let data = makeImage()?.dataProvider?.data as Data?, data.count >= width * height else { return nil }
        return Array(data.prefix(width * height))
    }
}
