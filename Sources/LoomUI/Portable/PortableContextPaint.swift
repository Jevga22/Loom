#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomGeometry

public typealias CGPath = LoomShapePath

public extension LoomShapePath {
    init(roundedRect rect: CGRect, cornerWidth: CGFloat, cornerHeight: CGFloat, transform: CGAffineTransform?) {
        let rect = rect.standardized
        let width = max(0, min(cornerWidth, rect.width / 2)), height = max(0, min(cornerHeight, rect.height / 2))
        if width > 0, height > 0 {
            let corner = (width, height)
            self.init(roundedRect: rect, topLeading: corner, topTrailing: corner, bottomTrailing: corner, bottomLeading: corner)
        } else {
            self.init()
            add(rect: rect)
        }
        if let transform { self = mapped { $0.applying(transform) } }
    }

    internal mutating func add(rect: CGRect) {
        elements += [.move(rect.origin), .line(CGPoint(x: rect.maxX, y: rect.minY)), .line(CGPoint(x: rect.maxX, y: rect.maxY)), .line(CGPoint(x: rect.minX, y: rect.maxY)), .close]
    }
}

public typealias LoomContextNativeShape = Never
public typealias LoomContextNativeColor = Never

enum LoomContextTextSource {
    case lines(LoomHostTextLayout?, [LoomContextTexts.Picture], CGPoint)
}

extension LoomContextText {
    init(_ lines: LoomHostTextLayout?, pictures: [LoomContextTexts.Picture], at point: CGPoint) {
        self.init(.lines(lines, pictures, point))
    }
}

extension LoomContextColor {
    var color: LoomColor {
        switch self {
        case let .coreGraphics(color): return color
        case let .native(never): switch never {}
        }
    }
}

public struct LoomContextCanvas: LoomPaintCanvas {
    public typealias Shape = LoomContextShape
    public typealias Color = LoomContextColor

    let layer: LoomBridgeObject
    let texts: LoomContextTexts

    private func set(_ operation: Int, value: Double = 0, color: LoomColor? = nil) {
        _ = layer.use { loom_picture_layer_ink_state($0, UInt32(operation), value, LoomPicturePixel(LoomLayerRaster.premultiplied(color))) }
    }

    public func save() { set(LOOM_INK_SAVE) }
    public func restore() { set(LOOM_INK_RESTORE) }
    public func translate(x: CGFloat, y: CGFloat) { concatenate(CGAffineTransform(translationX: x, y: y)) }
    public func scale(x: CGFloat, y: CGFloat) { concatenate(CGAffineTransform(scaleX: x, y: y)) }
    public func concatenate(_ transform: CGAffineTransform) {
        let t = LoomPictureTransform(a: transform.a, b: transform.b, c: transform.c, d: transform.d, tx: transform.tx, ty: transform.ty)
        _ = layer.use { loom_picture_layer_ink_transform($0, t) }
    }

    public func setFill(_ color: Color) { set(LOOM_INK_FILL_COLOR, color: color.color) }
    public func setStroke(_ color: Color) { set(LOOM_INK_STROKE_COLOR, color: color.color) }
    public func setLine(width: CGFloat) { set(LOOM_INK_WIDTH, value: width) }
    public func setLine(cap: LoomStrokeCap) { set(LOOM_INK_CAP, value: Double(cap.rawValue)) }
    public func setLine(join: LoomStrokeJoin) { set(LOOM_INK_JOIN, value: Double(join.rawValue)) }
    public func setLine(dash: [CGFloat]) { send(LOOM_INK_DASH, 0, numbers: dash.map { Double($0) }) }

    private func send(_ operation: Int, _ kind: Int, frame: CGRect = .zero, width: CGFloat = 0, numbers: [Double] = []) {
        _ = layer.use { loom_picture_layer_ink_shape($0, UInt32(operation), UInt32(kind), LoomPictureRect(frame), width, numbers, numbers.count) }
    }

    private func draw(_ shape: Shape, _ operation: Int, width: CGFloat = 0) {
        switch shape {
        case let .rect(frame): send(operation, LOOM_INK_RECT, frame: frame, width: width)
        case let .ellipse(frame): send(operation, LOOM_INK_ELLIPSE, frame: frame, width: width)
        case let .path(path): send(operation, LOOM_INK_PATH, width: width, numbers: path.layerElements)
        case let .native(never): switch never {}
        }
    }

    public func fill(_ shape: Shape) { draw(shape, LOOM_INK_FILL) }
    public func fill(rect: CGRect) { send(LOOM_INK_FILL, LOOM_INK_RECT, frame: rect) }
    public func stroke(_ shape: Shape, width: CGFloat) { draw(shape, LOOM_INK_STROKE, width: width) }
    public func clip(to shape: Shape) { draw(shape, LOOM_INK_CLIP) }
    public func clip(to rect: CGRect, mask: LoomPixelImage) { draw(mask, rect, LOOM_INK_MASK) }

    private func draw(_ picture: LoomPixelImage, _ frame: CGRect, _ operation: Int) {
        guard let grid = LoomPixelGrid(picture) else { return }
        let rows = LoomPictureRows(width: grid.width, height: grid.height, stride: grid.bytesPerRow)
        _ = layer.use { loom_picture_layer_ink_image($0, rows, grid.pixels, grid.pixels.count, UInt32(operation), LoomPictureRect(frame)) }
    }

    public func draw(text: LoomContextText, dirtyRect: CGRect) {
        let unit = layer.use(loom_picture_layer_ink_bounds).scale
        guard unit > 0 else { return }
        func show(_ picture: LoomContextTexts.Picture?, at point: CGPoint) {
            guard let picture else { return }
            let frame = picture.frame.offsetBy(dx: point.x, dy: point.y)
            if frame.intersects(dirtyRect) { draw(picture.image, frame, LOOM_INK_TEXT) }
        }
        switch text.storage {
        case let .point(label, point):
            show(texts.picture(of: label, width: .greatestFiniteMagnitude, scale: unit), at: point)
        case let .rect(label, rect):
            save()
            clip(to: .rect(rect))
            show(texts.picture(of: label, width: rect.width, scale: unit), at: rect.origin)
            restore()
        case let .native(.lines(layout, pictures, point)):
            if let layout, CGRect(origin: point, size: layout.size).insetBy(dx: -2, dy: -2).intersects(dirtyRect) {
                show(LoomContextTexts.picture(of: layout, scale: unit), at: point)
            }
            for picture in pictures { show(picture, at: point) }
        }
    }

    public func draw(ink: LoomContextInk, dirtyRect: CGRect) {
        let bounds = layer.use(loom_picture_layer_ink_bounds)
        guard bounds.scale > 0, let picture = ink.picture(in: dirtyRect.intersection(bounds.frame.rect), scale: bounds.scale) else { return }
        draw(picture.image, picture.frame, LOOM_INK_IMAGE)
    }
}
#endif
