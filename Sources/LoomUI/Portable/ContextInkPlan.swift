import LoomCore
import LoomGeometry

protocol LoomInkCanvas {
    associatedtype Shape
    associatedtype Item
    associatedtype Shadow

    func save()
    func restore()
    func concatenate(_ transform: CGAffineTransform)
    func clip(to shape: Shape)
    func clip(to rect: CGRect)
    func clip(_ content: Item, to mask: Item) -> Bool
    func beginLayer()
    func beginMask()
    func endLayer()
    func draw(_ item: Item)
    func cast(_ shadow: Shadow, of content: [LoomInkPlan<Self>])
}

indirect enum LoomInkPlan<Canvas: LoomInkCanvas> {
    case item(Canvas.Item, CGRect)
    case clip(Canvas.Shape, CGRect, [LoomInkPlan])
    case masked(CGRect, [LoomInkPlan], [LoomInkPlan])
    case transformed(CGAffineTransform, CGRect, [LoomInkPlan])
    case shadow(Canvas.Shadow, CGRect, [LoomInkPlan])

    static func masking(_ content: [LoomInkPlan], with mask: [LoomInkPlan], in frame: CGRect) -> [LoomInkPlan] {
        content.isEmpty || mask.isEmpty ? [] : [.masked(frame, content, mask)]
    }

    static func turning(_ content: [LoomInkPlan], by turn: LoomInkTurn) -> [LoomInkPlan] {
        guard case let .turned(transform) = turn else { return turn == .none ? content : [] }
        return content.isEmpty ? [] : [.transformed(transform, box(of: content).applying(transform), content)]
    }

    static func shadowing(_ content: [LoomInkPlan], with shadow: Canvas.Shadow, reaching extent: CGRect) -> [LoomInkPlan] {
        [.shadow(shadow, content.reduce(extent) { $0.union($1.bounds) }, content)]
    }

    static func box(of content: [LoomInkPlan]) -> CGRect { content.reduce(.null) { $0.union($1.bounds) } }

    var bounds: CGRect {
        switch self {
        case let .item(_, bounds), let .clip(_, bounds, _), let .masked(bounds, _, _), let .transformed(_, bounds, _), let .shadow(_, bounds, _): return bounds
        }
    }

    static func replay(_ plans: [LoomInkPlan], on canvas: Canvas, dirtyRect: CGRect) {
        for plan in plans where plan.bounds.intersects(dirtyRect) { plan.replay(on: canvas, dirtyRect: dirtyRect) }
    }

    private func replay(on canvas: Canvas, dirtyRect: CGRect) {
        switch self {
        case let .item(item, _):
            canvas.draw(item)
        case let .clip(shape, _, children):
            canvas.save()
            canvas.clip(to: shape)
            Self.replay(children, on: canvas, dirtyRect: dirtyRect)
            canvas.restore()
        case let .masked(bounds, content, mask):
            canvas.save()
            canvas.clip(to: bounds)
            if content.count == 1, mask.count == 1, case let .item(item, _) = content[0], case let .item(outline, _) = mask[0], canvas.clip(item, to: outline) {
                canvas.draw(item)
                canvas.restore()
                return
            }
            canvas.beginLayer()
            Self.replay(content, on: canvas, dirtyRect: dirtyRect)
            canvas.beginMask()
            Self.replay(mask, on: canvas, dirtyRect: bounds)
            canvas.endLayer()
            canvas.endLayer()
            canvas.restore()
        case let .transformed(transform, _, content):
            canvas.save()
            canvas.concatenate(transform)
            Self.replay(content, on: canvas, dirtyRect: dirtyRect.applying(transform.inverted()))
            canvas.restore()
        case let .shadow(shadow, _, content):
            canvas.cast(shadow, of: content)
            Self.replay(content, on: canvas, dirtyRect: dirtyRect)
        }
    }
}

enum LoomInkTurn: Equatable {
    case none
    case vanished
    case turned(CGAffineTransform)

    init?(_ style: ElementStyle, frame: CGRect) {
        let x = style.scale * style.scaleX, y = style.scale * style.scaleY
        if style.rotation == 0 && x == 1 && y == 1 { self = .none }
        else if !x.isFinite || !y.isFinite || x == 0 || y == 0 { self = .vanished }
        else {
            guard !style.flipsForRightToLeft else { return nil }
            let unit = style.transformAnchor
            let ax = frame.minX + frame.width * unit.x, ay = frame.minY + frame.height * unit.y
            self = .turned(CGAffineTransform(translationX: ax, y: ay).rotated(by: style.rotation * .pi / 180).scaledBy(x: x, y: y).translatedBy(x: -ax, y: -ay))
        }
    }
}

struct LoomInkShadow {
    let color: ColorRef?
    let usesTheme: Bool
    let followsContent: Bool
    let opacity: CGFloat
    let radius: CGFloat
    let offset: CGSize

    static func isNeeded(by style: ElementStyle) -> Bool { style.shadow > 0 || style.shadowStyle != .null }

    init?(_ style: ElementStyle) {
        guard !style.clip else { return nil }
        let fields: LoomRecord? = if case let .record(record) = style.shadowStyle { record } else { nil }
        usesTheme = fields != nil
        radius = fields?["radius"]?.asDouble ?? (usesTheme ? 6 : style.shadow)
        opacity = min(max(fields?["opacity"]?.asDouble ?? 0.18, 0), 1)
        offset = CGSize(width: fields?["x"]?.asDouble ?? 0, height: fields?["y"]?.asDouble ?? radius / 3)
        guard radius.isFinite, radius >= 0, offset.width.isFinite, offset.height.isFinite else { return nil }
        followsContent = usesTheme && (!style.pathData.isEmpty || fields?["path"] == .bool(false))
        color = fields.flatMap { ColorRef($0["color"] ?? .null) }
    }

    func extent(of box: CGRect) -> CGRect {
        box.offsetBy(dx: offset.width, dy: offset.height).insetBy(dx: -3 * radius, dy: -3 * radius)
    }

    func raster(of box: CGRect, scale: CGFloat) -> (pixels: CGRect, area: CGRect, away: CGFloat, offset: CGSize, blur: CGFloat)? {
        guard scale.isFinite, scale > 0 else { return nil }
        let pixels = extent(of: box).applying(CGAffineTransform(scaleX: scale, y: scale)).integral
        let area = pixels.applying(CGAffineTransform(scaleX: 1 / scale, y: 1 / scale))
        guard LoomRuntimeLimits.isSane(area), LoomRuntimeLimits.bitmap(width: area.width, height: area.height, scale: scale) != nil else { return nil }
        let away = 2 * (area.width + abs(offset.width))
        return (pixels, area, away, CGSize(width: (away + offset.width) * scale, height: -offset.height * scale), 2 * radius * scale)
    }
}

enum LoomInkPicture {
    static func deviceScale(_ t: CGAffineTransform) -> CGFloat { max(hypot(t.a, t.b), hypot(t.c, t.d)) }
    static func rasterScale(_ t: CGAffineTransform) -> CGFloat { max(1, ceil(deviceScale(t) * 4) / 4) }

    static func rect(pixels: CGSize, in bounds: CGRect, mode: String, imageScale: CGFloat) -> CGRect {
        switch mode {
        case "stretch", "resize": return bounds
        case "center": return LoomImagePlacement.center.rect(of: CGSize(width: pixels.width / imageScale, height: pixels.height / imageScale), in: bounds)
        case "fill", "aspectFill": return LoomImagePlacement.fill.rect(of: pixels, in: bounds)
        default: return LoomImagePlacement.fit.rect(of: pixels, in: bounds)
        }
    }
}
