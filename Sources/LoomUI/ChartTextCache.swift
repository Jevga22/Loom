import Foundation
import LoomGeometry
import CoreText
import LoomCore

struct ChartPalette {
    let isDark: Bool
    let text: CGColor
    let secondary: CGColor
    let accent: CGColor
    let card: CGColor
    let background: CGColor
    let separator: CGColor
    let surface: CGColor
    let gridLine: CGColor
    let baseLine: CGColor
    let barGridLine: CGColor
    let hoverLine: CGColor
    let tooltipBackground: CGColor
    let tooltipBorder: CGColor
    let tooltipShadowOpacity: Float
    let previewTint: CGColor
    let previewFrame: CGColor
    let previewHandle: CGColor
    let zoomOutBackground: CGColor
    let zoomOutBorder: CGColor
    let skeletonBase: CGColor
    let skeletonShine: CGColor

    init(theme: LoomTheme) {
        self.isDark = theme.isDark
        self.text = theme.color(nil, default: "text")
        self.secondary = theme.color(nil, default: "secondary")
        self.accent = theme.color(nil, default: "accent")
        self.card = theme.color(nil, default: "card")
        self.background = theme.color(nil, default: "background")
        self.separator = theme.color(nil, default: "separator")
        self.surface = theme.color(nil, default: "surface")
        let colors = ChartColors(dark: theme.isDark)
        self.gridLine = LoomTheme.rgb(colors.gridLine)
        self.baseLine = LoomTheme.rgb(colors.baseLine)
        self.barGridLine = LoomTheme.rgb(colors.barGridLine)
        self.hoverLine = baseLine
        self.tooltipBackground = card.copy(alpha: CGFloat(colors.tooltipOpacity)) ?? card
        self.tooltipBorder = LoomTheme.rgb(colors.tooltipBorder)
        self.tooltipShadowOpacity = Float(colors.tooltipShadow.alpha)
        let track = theme.color(nil, default: "track")
        self.previewTint = track.copy(alpha: 0.4) ?? track
        self.previewFrame = LoomTheme.rgb(colors.previewFrame)
        self.previewHandle = LoomTheme.rgb(colors.previewHandle)
        self.zoomOutBackground = LoomTheme.rgb(colors.zoomOutBackground)
        self.zoomOutBorder = LoomTheme.rgb(colors.zoomOutBorder)
        self.skeletonBase = LoomTheme.rgb(colors.skeletonBase)
        self.skeletonShine = LoomTheme.rgb(colors.skeletonShine)
    }

    subscript(line: ChartAxisLine) -> CGColor {
        switch line {
        case .grid: return gridLine
        case .barGrid: return barGridLine
        case .baseline: return baseLine
        }
    }

    func seriesColor(_ s: ChartSeries, index: Int, theme: LoomTheme) -> CGColor {
        if isDark, let dark = s.darkColor, let c = theme.colorOrNil(dark) { return c }
        if let light = s.color, let c = theme.colorOrNil(light) { return c }
        return LoomTheme.rgb(ChartColors.fallbackSeries(index))
    }
}

private extension LoomTheme {
    static func rgb(_ tint: ChartTint) -> CGColor { rgb(tint.rgb, CGFloat(tint.alpha)) }
}

enum ChartTextCache {
    struct Key: Hashable {
        let text: String
        let sizeTenths: Int
        let weightRaw: Int
        let color: CGColor
        let scaleTenths: Int
        let currencyIcon: String
        let space: CGColorSpace
    }

    private static var images: [Key: (image: CGImage, size: CGSize)] = [:]
    private static var widths: [ChartTextWidthKey: CGFloat] = [:]

    static func font(size: CGFloat, weight: LoomFontWeight, rounded: Bool = false) -> LoomFont {
        let base = LoomFont.systemFont(ofSize: size, weight: weight)
        if rounded, let f = base.loomRounded(size: size) {
            return f
        }
        return base
    }

    private static func weightCode(_ weight: LoomFontWeight) -> Int {
        switch weight {
        case .medium: return ChartFontWeightCode.medium.rawValue
        case .semibold: return ChartFontWeightCode.semibold.rawValue
        case .bold: return ChartFontWeightCode.bold.rawValue
        default: return ChartFontWeightCode.regular.rawValue
        }
    }

    static func measureWidth(_ text: String, size: CGFloat, weight: LoomFontWeight) -> CGFloat {
        let wk = ChartTextWidthKey(text: text, size: size, weightRaw: weightCode(weight))
        if let hit = widths[wk] { return hit }
        let f = font(size: size, weight: weight)
        let line = LoomCoreTextBackend.line(text, font: f)
        let w = ceil(LoomTypesetter.lineWidth(line))
        if widths.count > 1024 { widths.removeAll(keepingCapacity: true) }
        widths[wk] = w
        return w
    }

    static func label(
        _ text: String,
        size: CGFloat,
        weight: LoomFontWeight,
        color: CGColor,
        scale: CGFloat,
        space: CGColorSpace,
        currencyIcon: String = "",
        rounded: Bool = false
    ) -> (image: CGImage, size: CGSize)? {
        guard !text.isEmpty else { return nil }
        let s = max(1, scale)
        let key = Key(
            text: text,
            sizeTenths: Int((size * 10).rounded()) + (rounded ? 10000 : 0),
            weightRaw: weightCode(weight),
            color: color,
            scaleTenths: Int((s * 10).rounded()),
            currencyIcon: currencyIcon,
            space: space
        )
        if let hit = images[key] { return hit }

        let f = font(size: size, weight: weight, rounded: rounded)
        let line = LoomCoreTextBackend.line(text, font: f, ink: color)
        var ascent: CGFloat = 0
        var descent: CGFloat = 0
        var leading: CGFloat = 0
        let rawW = CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, &leading))
        let layout = ChartAxisLabelLayout(textSize: CGSize(width: rawW, height: ascent + descent), hasIcon: !currencyIcon.isEmpty)
        let pw = Int(ceil(layout.size.width * s))
        let ph = Int(ceil(layout.size.height * s))
        guard pw > 0, ph > 0, let bitmap = LoomBitmap(width: pw, height: ph, space: space) else { return nil }
        let ctx = bitmap.context
        ctx.translateBy(x: 0, y: CGFloat(ph))
        ctx.scaleBy(x: s, y: -s)
        ctx.setShouldAntialias(true)
        ctx.setShouldSmoothFonts(true)

        if !currencyIcon.isEmpty {
            drawCurrencyIcon(currencyIcon, in: ctx, origin: layout.iconOrigin, color: color)
        }
        draw(line, in: ctx, at: CGPoint(x: layout.textX, y: ceil(ascent) + 0.5))

        guard let img = bitmap.makeImage() else { return nil }
        let out = (img, layout.size)
        if images.count > 1024 { images.removeAll(keepingCapacity: true) }
        images[key] = out
        return out
    }

    static func draw(_ text: String, font: LoomFont, color: CGColor, in ctx: CGContext, at baseline: CGPoint) {
        draw(LoomCoreTextBackend.line(text, font: font, ink: color), in: ctx, at: baseline)
    }

    private static func draw(_ line: CTLine, in ctx: CGContext, at baseline: CGPoint) {
        ctx.saveGState()
        ctx.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        ctx.textPosition = baseline
        CTLineDraw(line, ctx)
        ctx.restoreGState()
    }

    static func drawCurrencyIcon(_ currency: String, in ctx: CGContext, origin: CGPoint, color: CGColor) {
        guard let icon = ChartCurrencyIcon(currency: currency) else { return }
        ctx.saveGState()
        ctx.translateBy(x: origin.x, y: origin.y)
        for outline in icon.outlines {
            for step in outline {
                switch step {
                case let .move(point): ctx.move(to: point)
                case let .line(point): ctx.addLine(to: point)
                case let .curve(point, control): ctx.addQuadCurve(to: point, control: control)
                case .close: ctx.closePath()
                }
            }
            switch icon.paint {
            case let .stroke(width):
                ctx.setStrokeColor(color)
                ctx.setLineWidth(width)
                ctx.setLineJoin(.round)
                ctx.strokePath()
            case let .fill(tint):
                ctx.setFillColor(LoomTheme.rgb(tint))
                ctx.fillPath()
            }
        }
        ctx.restoreGState()
    }

    static func clear() {
        images.removeAll()
        widths.removeAll()
    }
}

extension ChartSiblings {
    static func find(from element: Element) -> (chart: ChartLayer?, preview: ChartPreviewLayer?, legend: ChartLegendLayer?) {
        find(from: element, chartLayer: { $0.renderObject as? ChartLayer }, previewLayer: { $0.renderObject as? ChartPreviewLayer },
             legendLayer: { $0.renderObject as? ChartLegendLayer })
    }
}
