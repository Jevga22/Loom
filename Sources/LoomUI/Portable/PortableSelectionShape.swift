#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomGeometry

public struct LoomShapePath: Equatable {
    public enum Element: Equatable {
        case move(CGPoint)
        case line(CGPoint)
        case curve(CGPoint, CGPoint, CGPoint)
        case close
    }

    public internal(set) var elements: [Element] = [] { didSet { rounded = nil } }
    var rounded: Rounded?

    struct Rounded: Equatable {
        let rect: CGRect
        let corners: LoomCornerGeometry
    }

    public var isEmpty: Bool { elements.isEmpty }

    public var boundingBoxOfPath: CGRect {
        elements.reduce(CGRect.null) { box, element in
            switch element {
            case let .move(point), let .line(point), let .curve(_, _, point): return box.union(CGRect(origin: point, size: .zero))
            case .close: return box
            }
        }
    }
}

public extension LoomSelectionShape {
    static func path(_ rects: [CGRect], radius: CGFloat) -> LoomShapePath {
        var path = LoomShapePath()
        for group in groups(rects) { append(outline(group), outerRadius: radius, innerRadius: radius, to: &path) }
        return path
    }

    static func svg(_ path: LoomShapePath, offset: CGPoint = .zero) -> String {
        path.elements.map { element in
            switch element {
            case let .move(point): return svgCommand("M", [point], offset: offset)
            case let .line(point): return svgCommand("L", [point], offset: offset)
            case let .curve(first, second, end): return svgCommand("C", [first, second, end], offset: offset)
            case .close: return "Z"
            }
        }.joined(separator: " ")
    }

    static func blockImage(_ rects: [CGRect], color: LoomColor, scale: CGFloat, space: LoomColorSpace, outerRadius: CGFloat, innerRadius: CGFloat, flipped: Bool) -> (origin: CGPoint, image: LoomPixelImage)? {
        let frame = rects.reduce(CGRect.null) { $0.union($1) }
        let w = (frame.width * scale).rounded(.up), h = (frame.height * scale).rounded(.up)
        guard !frame.isEmpty, scale > 0, (1...8192).contains(w), (1...8192).contains(h),
              outerRadius.isFinite, innerRadius.isFinite, rects.count <= 1_048_576,
              let color = LoomTheme.srgbComponents(color) else { return nil }
        let width = Int(w), height = Int(h)
        var params = [frame.minX, frame.minY, scale, outerRadius, innerRadius, flipped ? 1 : 0]
        params.append(contentsOf: color.map { CGFloat($0) })
        for r in rects { params.append(contentsOf: [r.minX, r.minY, r.width, r.height]) }
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        guard LoomPixelEffect.block.draw(&pixels, width: width, height: height, rowBytes: width * 4, params) else { return nil }
        return LoomBitmap.image(pixels, width: width, height: height, bytesPerRow: width * 4, space: space).map { (frame.origin, $0) }
    }

    private static func append(_ points: [CGPoint], outerRadius: CGFloat, innerRadius: CGFloat, to path: inout LoomShapePath) {
        let reach: CGFloat = 0.5522847498
        var pen = CGPoint.zero
        func toward(_ point: CGPoint, from corner: CGPoint, by distance: CGFloat) -> CGPoint {
            let length = hypot(point.x - corner.x, point.y - corner.y)
            guard length > 0 else { return corner }
            return CGPoint(x: corner.x + (point.x - corner.x) / length * distance, y: corner.y + (point.y - corner.y) / length * distance)
        }
        for segment in LoomSelectionShapeModel.segments(points, outerRadius: outerRadius, innerRadius: innerRadius) {
            switch segment {
            case let .move(point):
                path.elements.append(.move(point))
                pen = point
            case let .line(point):
                path.elements.append(.line(point))
                pen = point
            case let .arc(corner, next, radius):
                let start = toward(pen, from: corner, by: radius), end = toward(next, from: corner, by: radius)
                if start != pen { path.elements.append(.line(start)) }
                path.elements.append(.curve(toward(corner, from: start, by: radius * reach), toward(corner, from: end, by: radius * reach), end))
                pen = end
            case .close: path.elements.append(.close)
            }
        }
    }
}
#endif
