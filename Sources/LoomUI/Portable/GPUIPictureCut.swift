#if DEBUG || LOOM_BENCH || LOOM_PORTABLE
import Foundation

struct GPUIPicturePart: Equatable {
    static let whole = CGRect(x: 0, y: 0, width: 1, height: 1)

    let source: CGRect
    let natural: CGSize

    init?(_ part: CGRect, of pixels: CGSize, scale: CGFloat, flipped: Bool) {
        let source = part == Self.whole ? Self.whole : Self.upright(part, flipped: flipped)
        let density = max(0.01, scale)
        let natural = CGSize(width: pixels.width * source.width / density, height: pixels.height * source.height / density)
        guard natural.width > 0, natural.height > 0 else { return nil }
        self.source = source
        self.natural = natural
    }

    static func upright(_ part: CGRect, flipped: Bool) -> CGRect {
        flipped ? part : CGRect(x: part.origin.x, y: 1 - part.origin.y - part.size.height, width: part.size.width, height: part.size.height)
    }
}

struct GPUIPictureCut: Equatable {
    let limits: CGRect
    private let part: CGRect
    private let target: CGRect

    init?(_ part: CGRect, at target: CGRect, within frame: CGRect? = nil) {
        var limits = CGRect(x: target.minX - part.minX / part.width * target.width, y: target.minY - part.minY / part.height * target.height,
                            width: target.width / part.width, height: target.height / part.height)
        limits = limits.intersection(target)
        if let frame { limits = limits.intersection(frame) }
        guard !limits.isNull, limits.width > 0, limits.height > 0 else { return nil }
        self.limits = limits
        self.part = part
        self.target = target
    }

    var source: CGRect {
        guard limits != target else { return part }
        let x = part.width / target.width, y = part.height / target.height
        return CGRect(x: part.minX + (limits.minX - target.minX) * x, y: part.minY + (limits.minY - target.minY) * y,
                      width: limits.width * x, height: limits.height * y)
    }

    func leavesGap(in frame: CGRect) -> Bool {
        abs(limits.minX - frame.minX) > 0.01 || abs(limits.maxX - frame.maxX) > 0.01
            || abs(limits.minY - frame.minY) > 0.01 || abs(limits.maxY - frame.maxY) > 0.01
    }
}

struct GPUIPictureSlices: Equatable {
    private struct Edges: Equatable {
        let start: CGFloat
        let near: CGFloat
        let far: CGFloat
        let end: CGFloat

        subscript(index: Int) -> CGFloat {
            switch index {
            case 0: return start
            case 1: return near
            case 2: return far
            default: return end
            }
        }

        func isOpen(_ index: Int) -> Bool { self[index + 1] > self[index] }
    }

    private let x: Edges
    private let y: Edges
    private let u: Edges
    private let v: Edges
    private let source: CGRect
    private let texel: CGSize

    init(_ part: GPUIPicturePart, of pixels: CGSize, center: CGRect, in frame: CGRect, scale: CGSize, device: CGFloat) {
        x = Self.edges(frame.minX, frame.width, part.natural.width * scale.width, center.minX, center.maxX, device)
        y = Self.edges(frame.minY, frame.height, part.natural.height * scale.height, center.minY, center.maxY, device)
        u = Edges(start: 0, near: center.minX, far: center.maxX, end: 1)
        v = Edges(start: 0, near: center.minY, far: center.maxY, end: 1)
        source = part.source
        texel = CGSize(width: 1 / pixels.width, height: 1 / pixels.height)
    }

    private static func edges(_ start: CGFloat, _ length: CGFloat, _ size: CGFloat, _ low: CGFloat, _ high: CGFloat, _ device: CGFloat) -> Edges {
        var head = low * size, tail = (1 - high) * size
        if head + tail > length, head + tail > 0 {
            let ratio = length / (head + tail)
            head *= ratio
            tail *= ratio
        }
        let near = ((start + head) * device).rounded() / device, far = ((start + length - tail) * device).rounded() / device
        return Edges(start: start, near: near, far: max(near, far), end: start + length)
    }

    func target(row: Int, column: Int) -> CGRect? {
        guard y.isOpen(row), v[row + 1] >= v[row], x.isOpen(column), u[column + 1] >= u[column] else { return nil }
        return CGRect(x: x[column], y: y[row], width: x[column + 1] - x[column], height: y[row + 1] - y[row])
    }

    func source(row: Int, column: Int) -> CGRect {
        let width = max(texel.width, (u[column + 1] - u[column]) * source.width), height = max(texel.height, (v[row + 1] - v[row]) * source.height)
        return CGRect(x: min(source.minX + u[column] * source.width, source.maxX - width),
                      y: min(source.minY + v[row] * source.height, source.maxY - height), width: width, height: height)
    }
}
#endif
