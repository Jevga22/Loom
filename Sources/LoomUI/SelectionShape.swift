import LoomCore
import LoomGeometry
import Foundation

extension LoomSelectionShape {
    public static func path(_ rects: [CGRect], radius: CGFloat) -> CGPath {
        let path = CGMutablePath()
        for group in groups(rects) {
            append(outline(group), outerRadius: radius, innerRadius: radius, to: path)
        }
        return path
    }

    public static func blockImage(_ rects: [CGRect], color: CGColor, scale: CGFloat, space: CGColorSpace,
                                  outerRadius: CGFloat, innerRadius: CGFloat, flipped: Bool) -> (origin: CGPoint, image: CGImage)? {
        let frame = rects.reduce(CGRect.null) { $0.union($1) }
        guard !frame.isEmpty else { return nil }
        return LoomRaster.image(in: frame, scale: scale, flipped: flipped, space: space) {
            fillBlock(rects, color: color, outerRadius: outerRadius, innerRadius: innerRadius, in: $0)
        }.map { (frame.origin, $0) }
    }

    public static func fillBlock(_ rects: [CGRect], color: CGColor, outerRadius: CGFloat, innerRadius: CGFloat, in context: CGContext) {
        guard !rects.isEmpty, outerRadius.isFinite, innerRadius.isFinite else { return }
        context.saveGState()
        context.clip(to: rects.reduce(CGRect.null) { $0.union($1) })
        context.beginTransparencyLayer(auxiliaryInfo: nil)
        context.setBlendMode(.copy)
        context.setFillColor(color)
        for rect in rects { context.fill(rect) }
        let clear = CGColor(gray: 0, alpha: 0)
        for corner in LoomBlockCorner.all(rects, outerRadius: outerRadius, innerRadius: innerRadius) {
            if corner.isInner {
                context.setFillColor(color)
                context.fill(corner.square)
                context.setFillColor(clear)
            } else {
                context.clear(corner.square)
                context.setFillColor(color)
            }
            context.fillEllipse(in: CGRect(origin: corner.center, size: .zero).insetBy(dx: -corner.radius, dy: -corner.radius))
        }
        context.endTransparencyLayer()
        context.restoreGState()
    }

    static func append(_ points: [CGPoint], outerRadius: CGFloat, innerRadius: CGFloat, to path: CGMutablePath) {
        for segment in LoomSelectionShapeModel.segments(points, outerRadius: outerRadius, innerRadius: innerRadius) {
            switch segment {
            case let .move(point): path.move(to: point)
            case let .line(point): path.addLine(to: point)
            case let .arc(corner, next, radius): path.addArc(tangent1End: corner, tangent2End: next, radius: radius)
            case .close: path.closeSubpath()
            }
        }
    }

    public static func svg(_ path: CGPath, offset: CGPoint = .zero) -> String {
        var parts: [String] = []
        path.applyWithBlock { element in
            let e = element.pointee
            switch e.type {
            case .moveToPoint: parts.append(svgCommand("M", [e.points[0]], offset: offset))
            case .addLineToPoint: parts.append(svgCommand("L", [e.points[0]], offset: offset))
            case .addQuadCurveToPoint: parts.append(svgCommand("Q", [e.points[0], e.points[1]], offset: offset))
            case .addCurveToPoint: parts.append(svgCommand("C", [e.points[0], e.points[1], e.points[2]], offset: offset))
            case .closeSubpath: parts.append("Z")
            @unknown default: break
            }
        }
        return parts.joined(separator: " ")
    }
}
