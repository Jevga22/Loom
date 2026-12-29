import CLoomBridge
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
        guard let first = content.first else { return [] }
        return [.transformed(transform, content.dropFirst().reduce(first.bounds) { $0.union($1.bounds) }.applying(transform), content)]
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
        let unit = style.transformAnchor
        let t = loom_ink_turn(.init(frame), unit.x, unit.y, style.rotation, style.scale, style.scaleX, style.scaleY, style.flipsForRightToLeft)
        switch t.kind {
        case 0: self = .none
        case 1: self = .vanished
        case 3: self = .turned(CGAffineTransform(a: t.a, b: t.b, c: t.c, d: t.d, tx: t.tx, ty: t.ty))
        default: return nil
        }
    }
}

struct LoomInkShadow {
    private let info: LoomInkShadowInfo
    let color: ColorRef?
    var usesTheme: Bool { info.theme }
    var followsContent: Bool { info.follows }
    var opacity: CGFloat { info.opacity }
    var radius: CGFloat { info.radius }
    var offset: CGSize { CGSize(width: info.x, height: info.y) }

    static func isNeeded(by style: ElementStyle) -> Bool { style.shadow > 0 || style.shadowStyle != .null }

    init?(_ style: ElementStyle) {
        let fields: LoomRecord?
        if case let .record(record) = style.shadowStyle { fields = record } else { fields = nil }
        func number(_ name: String) -> LoomInkNumber {
            let value = fields?[name]?.asDouble
            return LoomInkNumber(value: value ?? 0, present: value != nil)
        }
        info = loom_ink_shadow(style.shadow, style.clip, fields != nil, !style.pathData.isEmpty, fields?["path"] == .bool(false),
                               number("radius"), number("opacity"), number("x"), number("y"))
        guard info.valid else { return nil }
        color = fields.flatMap { ColorRef($0["color"] ?? .null) }
    }

    func extent(of box: CGRect) -> CGRect { loom_ink_extent(info, .init(box)).tokenRect }

    func raster(of box: CGRect, scale: CGFloat) -> (pixels: CGRect, area: CGRect, away: CGFloat, offset: CGSize, blur: CGFloat)? {
        let r = loom_ink_raster(info, .init(box), scale, LoomRuntimeLimits.bitmapSide, LoomRuntimeLimits.bitmapPixels)
        guard r.valid else { return nil }
        return (r.pixels.tokenRect, r.area.tokenRect, CGFloat(r.away), CGSize(width: r.x, height: r.y), CGFloat(r.blur))
    }
}
