import CLoomBridge
import Foundation
import LoomApp; import LoomCore
import LoomGeometry

struct LoomPixelGrid {
    let width: Int
    let height: Int
    let bytesPerRow: Int
    let pixels: [UInt8]

    var holdsItsRows: Bool { LoomBitmapPlan.holds(pixels.count, width: width, height: height, bytesPerRow: bytesPerRow) }

    @inline(__always)
    func bytes(_ x: Int, _ y: Int) -> SIMD4<UInt8> {
        let start = max(0, min(height - 1, y)) * bytesPerRow + max(0, min(width - 1, x)) * 4
        return SIMD4(pixels[start], pixels[start + 1], pixels[start + 2], pixels[start + 3])
    }

    func pixel(_ x: Int, _ y: Int) -> SIMD4<Float> { SIMD4<Float>(SIMD4<Int32>(truncatingIfNeeded: bytes(x, y))) / 255 }
}

struct LoomPixelProgram {
    typealias Outline = (shape: Shape, transform: CGAffineTransform)

    enum Shape {
        case rect(CGRect)
        case ellipse(CGRect)
        case roundedRect(CGRect, CGFloat)
        case path([Double])

        init?(_ data: String, box: CGSize, in rect: CGRect, evenOdd: Bool = false) {
            let target = LoomPathTarget(kind: UInt32(LOOM_PATH_MASK), x: rect.minX, y: rect.maxY, width: rect.width, height: rect.height, box_width: box.width, box_height: box.height)
            var result = LoomPathData.read(data, target: target)
            guard result.whole else { return nil }
            if evenOdd { result.values[0] = 1 }
            self = .path(result.values)
        }

        var bounds: CGRect {
            switch self {
            case let .rect(rect), let .ellipse(rect), let .roundedRect(rect, _): return rect
            case let .path(program):
                var box = [Double](repeating: 0, count: 4)
                guard loom_pixels_bounds(program, program.count, &box, box.count) == LOOM_BRIDGE_DONE else { return .null }
                return CGRect(x: box[0], y: box[1], width: box[2], height: box[3])
            }
        }
    }

    static func joined(_ areas: [Outline], evenOdd: Bool, width: Int, height: Int, isCrisp: Bool = false, within mask: [Float]? = nil, pathRule: Bool? = nil) -> [Float] {
        var program = LoomPixelProgram([Double(width), Double(height), evenOdd ? 1 : 0, isCrisp ? 1 : 0]), values = [Float](repeating: 0, count: width * height)
        for area in areas {
            program.add(area.transform)
            program.add(area.shape, pathRule: pathRule)
        }
        let mask = mask ?? []
        return loom_pixels_coverage(program.numbers, program.numbers.count, mask, mask.count, &values, values.count) == LOOM_BRIDGE_DONE ? values : values.map { _ in 0 }
    }

    private static let blends: [LoomPictureDrawing.Blend] = [.normal, .copy, .softLight, .sourceIn, .destinationIn, .destinationOut, .difference]
    private static let qualities: [LoomPictureDrawing.Quality] = [.high, .none, .low, .medium]

    private var numbers: [Double]
    private var images: [(image: LoomPixelImage, grid: LoomPixelGrid)] = []
    private var masks: [LoomPictureDrawing.Mask] = []
    private var isHidden = false

    init(_ numbers: [Double]) { self.numbers = numbers }

    consuming func draw(into pixels: inout [UInt8], mask: [Float] = []) -> Bool {
        if numbers.count == 10 && numbers[3] != 2 { return true }
        numbers[9] = Double(images.count)
        for (_, grid) in images { numbers += [Double(grid.width), Double(grid.height), Double(grid.bytesPerRow), Double(grid.pixels.count)] }
        let bytes = images.count == 1 ? images[0].grid.pixels : images.reduce(into: []) { $0 += $1.grid.pixels }
        return loom_pixels_draw(numbers, numbers.count, bytes, bytes.count, mask, mask.count, &pixels, pixels.count) == LOOM_BRIDGE_DONE
    }

    func holdsAnotherImage(than step: LoomPictureDrawing.Step) -> Bool {
        guard !images.isEmpty else { return false }
        func missing(_ image: LoomPixelImage) -> Bool { !images.contains { $0.image == image } }
        if case let .image(image, _, _) = step.content, missing(image) { return true }
        for case let .image(image, _) in step.masks.lazy.map(\.shape) where missing(image) { return true }
        return false
    }

    mutating func add(_ step: LoomPictureDrawing.Step, _ transform: CGAffineTransform, base: CGAffineTransform, width: Int, height: Int, grid: (LoomPixelImage) -> LoomPixelGrid?) {
        if step.masks != masks {
            masks = step.masks
            let start = numbers.count
            numbers += [1, Double(masks.count)]
            isHidden = !masks.allSatisfy { add($0, $0.transform.concatenating(base), width: width, height: height, grid: grid) }
            if isHidden { numbers.removeSubrange(start...) }
        }
        guard !isHidden else { return }
        let start = numbers.count
        add(0, CGFloat(Self.blends.firstIndex(of: step.blend) ?? 0), step.opacity)
        switch step.content {
        case let .clear(rect):
            numbers.append(0)
            add(transform)
            add(.rect(rect))
        case let .fill(color, rect), let .ellipse(color, rect):
            numbers.append(1)
            add(color)
            add(transform)
            if case .ellipse = step.content { add(.ellipse(rect)) }
            else { add(.rect(rect)) }
        case let .ellipseStroke(color, rect, width):
            numbers.append(2)
            add(color)
            add(transform)
            add(rect.minX, rect.minY, rect.width, rect.height, width)
        case let .image(image, rect, quality):
            numbers.append(3)
            if !add(image, in: rect, quality, transform, width: width, height: height, grid: grid) { numbers.removeSubrange(start...) }
        case let .gradient(colors, locations, from, to):
            numbers.append(4)
            add(transform)
            add(from.x, from.y, to.x, to.y, CGFloat(colors.count))
            colors.forEach { add($0) }
            add(CGFloat(locations?.count ?? 0))
            locations?.forEach { add($0) }
        case .line: numbers.removeSubrange(start...)
        }
    }

    private mutating func add(_ mask: LoomPictureDrawing.Mask, _ transform: CGAffineTransform, width: Int, height: Int, grid: (LoomPixelImage) -> LoomPixelGrid?) -> Bool {
        let shape: Shape
        switch mask.shape {
        case let .image(image, quality):
            numbers.append(1)
            return add(image, in: mask.rect, quality, transform, width: width, height: height, grid: grid)
        case let .roundedRect(radius): shape = .roundedRect(mask.rect, radius)
        case let .path(data, box):
            guard let path = Shape(data, box: box, in: mask.rect) else { return false }
            shape = path
        }
        numbers.append(0)
        add(transform)
        add(shape)
        return true
    }

    private mutating func add(_ image: LoomPixelImage, in rect: CGRect, _ quality: LoomPictureDrawing.Quality, _ transform: CGAffineTransform, width: Int, height: Int, grid: (LoomPixelImage) -> LoomPixelGrid?) -> Bool {
        let frame = rect.applying(transform), determinant = transform.a * transform.d - transform.b * transform.c
        guard rect.width > 0, rect.height > 0, determinant != 0, determinant.isFinite, LoomRuntimeLimits.isSane(frame),
              frame.maxX > 0, frame.minX < CGFloat(width), frame.maxY > 0, frame.minY < CGFloat(height) else { return false }
        if !images.contains(where: { $0.image == image }) {
            guard let grid = grid(image), grid.holdsItsRows else { return false }
            images.append((image, grid))
        }
        add(transform)
        add(bounds: rect)
        add(frame.minX, frame.minY, frame.maxX, frame.maxY)
        numbers.append(Double(Self.qualities.firstIndex(of: quality) ?? 0))
        numbers.append(Double(images.firstIndex { $0.image == image } ?? 0))
        return true
    }

    private mutating func add(_ transform: CGAffineTransform) {
        for place in [transform, transform.inverted()] { add(place.a, place.b, place.c, place.d, place.tx, place.ty) }
    }

    private mutating func add(_ shape: Shape, pathRule: Bool? = nil) {
        switch shape {
        case .rect: numbers.append(0)
        case .ellipse: numbers.append(1)
        case let .roundedRect(_, radius): add(2, radius)
        case let .path(program):
            numbers.append(3)
            let start = numbers.count
            numbers += program
            if let pathRule { numbers[start] = pathRule ? 1 : 0 }
            return
        }
        add(bounds: shape.bounds)
    }

    private mutating func add(bounds rect: CGRect) {
        add(rect.minX, rect.minY, rect.width, rect.height)
    }

    @inline(__always)
    private mutating func add(_ values: CGFloat...) {
        for value in values { numbers.append(Double(value)) }
    }

    private mutating func add(_ color: LoomColor?) {
        guard let parts = color?.components, let first = parts.first, let alpha = parts.last, parts.count > 1 else { return add(0, 0, 0, 1) }
        if parts.count == 4 { add(parts[2], parts[1], first, alpha) } else { add(first, first, first, alpha) }
    }
}

private extension LoomPictureDrawing.Step {
    func withPicture(_ transform: CGAffineTransform) -> Self? {
        guard case let .line(label, rect) = content else { return self }
        return label.centeredPicture(size: rect.size, scale: hypot(transform.a, transform.b)).map {
            Self(content: .image($0, rect, .automatic), blend: blend, opacity: opacity, transform: self.transform, masks: masks)
        }
    }
}

struct LoomSoftwarePicture {
    struct Clip {
        let columns: Range<Int>
        let rows: Range<Int>
        let mask: [Float]?
        let isCrisp: Bool
    }

    let width: Int
    let height: Int
    let bytesPerRow: Int
    private(set) var pixels: [UInt8]
    private let isOpaque: Bool

    init?(_ drawing: LoomPictureDrawing, packedRows: Bool = false, corners: LoomImageOptions? = nil, grid: (LoomPixelImage) -> LoomPixelGrid?) {
        guard let (width, height) = LoomRuntimeLimits.bitmap(width: CGFloat(drawing.pixelWidth), height: CGFloat(drawing.pixelHeight), scale: 1) else { return nil }
        (self.width, self.height, isOpaque) = (width, height, drawing.isOpaque)
        bytesPerRow = packedRows ? width * 4 : LoomBitmapPlan.rowBytes(width)
        pixels = [UInt8](repeating: 0, count: bytesPerRow * height)
        guard isOpaque || !drawing.steps.isEmpty else { return }
        let base = CGAffineTransform(a: drawing.scale, b: 0, c: 0, d: -drawing.scale, tx: 0, ty: CGFloat(height))
        var program = start(clear: true)
        for step in drawing.steps {
            let transform = step.transform.concatenating(base)
            guard let step = step.withPicture(transform) else { continue }
            if program.holdsAnotherImage(than: step) {
                guard program.draw(into: &pixels) else { return nil }
                program = start()
            }
            program.add(step, transform, base: base, width: width, height: height, grid: grid)
        }
        guard program.draw(into: &pixels) else { return nil }
        if let corners, corners.hasCorners {
            guard LoomPixelEffect.image.draw(&pixels, width: width, height: height, rowBytes: bytesPerRow,
                                             [drawing.scale, corners.topLeft, corners.topRight, corners.bottomLeft, corners.bottomRight, 1]) else { return nil }
        }
    }

    @discardableResult
    mutating func paint(_ content: LoomPictureDrawing.Content, blend: LoomPictureDrawing.Blend, transform: CGAffineTransform, clip: Clip, grid: (LoomPixelImage) -> LoomPixelGrid?) -> Bool {
        let step = LoomPictureDrawing.Step(content: content, blend: blend, opacity: 1, transform: transform, masks: [])
        guard let step = step.withPicture(transform) else { return true }
        var program = start(clip)
        program.add(step, transform, base: .identity, width: width, height: height, grid: grid)
        return program.draw(into: &pixels, mask: clip.mask ?? [])
    }

    private func start(_ clip: Clip? = nil, clear: Bool = false) -> LoomPixelProgram {
        let columns = clip?.columns ?? 0 ..< width, rows = clip?.rows ?? 0 ..< height
        return LoomPixelProgram([Double(width), Double(height), Double(bytesPerRow), isOpaque ? (clear ? 2 : 1) : 0,
                                 Double(columns.lowerBound), Double(columns.upperBound), Double(rows.lowerBound), Double(rows.upperBound), clip?.isCrisp == true ? 1 : 0, 0])
    }

    var grid: LoomPixelGrid { LoomPixelGrid(width: width, height: height, bytesPerRow: bytesPerRow, pixels: pixels) }

    consuming func adjusted(_ adjust: (inout [UInt8], Int, Int, Int) -> Void) -> LoomPixelGrid {
        adjust(&pixels, width, height, bytesPerRow)
        return grid
    }
}
