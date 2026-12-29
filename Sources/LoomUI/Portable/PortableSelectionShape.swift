#if LOOM_PORTABLE
import CLoomBridge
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
        guard (1...1_048_576).contains(rects.count) else { return path }
        let lines = rects.map(LoomControlRect.init)
        var steps = Array(repeating: LoomInkPathStep(), count: min(lines.count * 10, 4096))
        let count = loom_ink_selection(lines, lines.count, radius, &steps, steps.count)
        if count > steps.count {
            steps = Array(repeating: LoomInkPathStep(), count: count)
            guard loom_ink_selection(lines, lines.count, radius, &steps, count) == count else { return path }
        }
        path.elements = steps.prefix(count).map { step in
            let point = CGPoint(x: step.x, y: step.y)
            switch step.kind {
            case 0: return .move(point)
            case 1: return .line(point)
            case 2: return .curve(CGPoint(x: step.ax, y: step.ay), CGPoint(x: step.bx, y: step.by), point)
            default: return .close
            }
        }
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
}
#endif
