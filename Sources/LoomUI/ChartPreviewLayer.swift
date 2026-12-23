import AppKit
import LoomCore

final class ChartPreviewLayer: LoomLayer {
    private let dataCache = ChartDataCache()
    weak var chartRenderer: Renderer?
    private var preview = ChartPreviewState()
    var data: ChartData { preview.data }
    var chartType: ChartType { preview.chartType }
    var options: ChartOptions { preview.options }
    private var theme: LoomTheme = .light
    private var palette = ChartPalette(theme: .light)
    var range: ClosedRange<Double> { preview.range }
    private var visibleMask: [Bool] { preview.visibleMask }
    private var pieData: ChartData? { preview.pieData }
    var isPieZoomed: Bool { preview.isPieZoomed }
    private var isPaged: Bool { preview.isPaged }
    private var dragMode: ChartPreviewInteraction.Drag?

    private let clipLayer = CALayer()
    private let miniPlotLayer = CALayer()
    private let leftTintLayer = CALayer()
    private let rightTintLayer = CALayer()
    private let frameLayer = CALayer()
    private let leftHandleLayer = CALayer()
    private let rightHandleLayer = CALayer()

    private var lastMiniKey: MiniKey?
    private var lastHandleKey: HandleKey?
    private(set) var miniRedraws = 0

    private struct HandleKey: Equatable {
        let size: CGSize
        let style: ChartVisualStyle
        let theme: Int
        let scale: CGFloat
        let space: CGColorSpace
    }

    private struct MiniKey: Equatable {
        let size: CGSize
        let scale: CGFloat
        let space: CGColorSpace
        let type: ChartType
        let dualAxis: Bool
        let visibleMask: [Bool]
        let themeIdentity: Int
        let dataCount: Int
        let seriesCount: Int
    }

    override func commonInit() {
        super.commonInit()
        delegate = LoomActionlessDelegate.shared
        for l in [clipLayer, miniPlotLayer, leftTintLayer, rightTintLayer, frameLayer, leftHandleLayer, rightHandleLayer] as [CALayer] {
            l.delegate = LoomActionlessDelegate.shared
        }
        clipLayer.masksToBounds = true
        clipLayer.cornerRadius = 9
        frameLayer.cornerRadius = 9
        frameLayer.borderWidth = 1.5
        addSublayer(clipLayer)
        clipLayer.addSublayer(miniPlotLayer)
        clipLayer.addSublayer(leftTintLayer)
        clipLayer.addSublayer(rightTintLayer)
        addSublayer(frameLayer)
        frameLayer.addSublayer(leftHandleLayer)
        frameLayer.addSublayer(rightHandleLayer)
    }

    func reset() {
        dataCache.clear()
        preview = ChartPreviewState()
        dragMode = nil
        lastMiniKey = nil
        lastHandleKey = nil
        miniRedraws = 0
        miniPlotLayer.contents = nil
        leftHandleLayer.contents = nil
        rightHandleLayer.contents = nil
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        let s = e.style
        self.theme = theme
        self.palette = ChartPalette(theme: theme)
        let nextData = chartRenderer?.resolveChartData(dataCache, x: s.axisX, series: s.series)
            ?? dataCache.resolve(x: s.axisX, series: s.series)
        if preview.configure(data: nextData, type: ChartType.parse(s.chartType), options: ChartOptions.parse(s.chartOptions),
                             range: s.chartRange, visible: s.chartVisible) {
            lastMiniKey = nil
            dragMode = nil
        }
        autoreleasepool { renderNow() }
    }

    func updateRange(_ value: Value) {
        if preview.updateRange(value) { layoutSelectionChrome() }
    }

    func applyInteractiveVisible(_ ids: [String]) {
        preview.applyInteractiveVisible(ids)
        renderNow()
    }

    func beginPieZoom(data: ChartData, range: ClosedRange<Double>) {
        preview.beginPieZoom(data: data, range: range)
        lastMiniKey = nil
        renderNow()
    }

    func endPieZoom() {
        preview.endPieZoom()
        lastMiniKey = nil
        renderNow()
    }

    func setInteractiveRange(_ range: ClosedRange<Double>) {
        preview.setInteractiveRange(range)
        layoutSelectionChrome()
    }

    func selectAdjacentPage(_ offset: Int) -> ClosedRange<Double>? {
        guard let pieData, let next = ChartPreviewInteraction.adjacentPage(of: range, offset: offset, count: pieData.count) else { return nil }
        setInteractiveRange(next)
        return next
    }

    override func layoutSublayers() {
        super.layoutSublayers()
        if bounds.width > 0 && bounds.height > 0 {
            renderNow()
        }
    }

    private func previewRect() -> CGRect {
        ChartPreviewLayout.previewRect(in: bounds)
    }

    private func renderNow() {
        guard bounds.width > 1 && bounds.height > 1 else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }

        let pr = previewRect()
        clipLayer.frame = pr
        clipLayer.cornerRadius = ChartPreviewLayout.cornerRadius(style: options.style)
        frameLayer.cornerRadius = clipLayer.cornerRadius
        renderMiniPlot(rect: pr)
        updateChromeStyle()
        layoutSelectionChrome()
    }

    private func renderMiniPlot(rect pr: CGRect) {
        let data = pieData ?? self.data
        let series = data.series
        guard ChartPreviewChrome.shouldRenderMiniPlot(isDataEmpty: data.isEmpty, width: pr.width, height: pr.height) else {
            miniPlotLayer.contents = nil
            lastMiniKey = nil
            return
        }
        let scale = max(1, contentsScale)
        let key = MiniKey(size: pr.size, scale: scale, space: rasterSpace, type: chartType, dualAxis: options.dualAxis, visibleMask: visibleMask,
                          themeIdentity: theme.identity, dataCount: data.count, seriesCount: series.count)
        guard key != lastMiniKey else { return }
        lastMiniKey = key
        miniRedraws += 1

        let (type, weights) = ChartPreviewLayout.miniPlotPlan(type: chartType, isPieZoomed: isPieZoomed,
                                                             seriesCount: series.count, visibleMask: visibleMask)
        let yBounds = ChartMath.visibleYRange(data: data, type: type, visible: visibleMask, weights: weights, window: 0..<data.count, dualAxis: options.dualAxis)
        let colors = series.enumerated().map { palette.seriesColor($0.element, index: $0.offset, theme: theme) }
        let input = ChartPlotInput(data: data, type: type, size: pr.size, scale: scale, range: 0...1,
                                   left: yBounds.left, right: yBounds.right, weights: weights, preview: true)
        miniPlotLayer.frame = CGRect(origin: .zero, size: pr.size)
        miniPlotLayer.contentsScale = input.scale
        miniPlotLayer.contents = ChartPlotGeometry().preview(input, colors: colors, space: rasterSpace)
    }

    private func updateChromeStyle() {
        let isGlass = options.style.isGlass
        let tint = isGlass ? palette.previewTint.copy(alpha: ChartPreviewChrome.glassTintAlpha) : palette.previewTint
        leftTintLayer.backgroundColor = tint
        rightTintLayer.backgroundColor = tint
        leftTintLayer.cornerRadius = clipLayer.cornerRadius
        rightTintLayer.cornerRadius = clipLayer.cornerRadius
        frameLayer.borderColor = palette.previewFrame
    }

    private func updateHandleImage(size: CGSize) {
        let scale = max(1, contentsScale)
        let key = HandleKey(size: size, style: options.style, theme: theme.identity, scale: scale, space: rasterSpace)
        guard key != lastHandleKey else { return }
        lastHandleKey = key

        let padding = ChartPreviewLayout.handlePadding
        let bitmapSize = ChartPreviewChrome.handleBitmapSize(handleSize: size, padding: padding, scale: scale)
        let width = bitmapSize.pixelWidth
        let height = bitmapSize.pixelHeight
        guard let bitmap = LoomBitmap(width: width, height: height, space: rasterSpace) else { return }
        let context = bitmap.context
        context.translateBy(x: 0, y: CGFloat(height))
        context.scaleBy(x: scale, y: -scale)

        let isGlass = options.style.isGlass
        let appearance = ChartPreviewChrome.handleAppearance(isGlass: isGlass, isDark: palette.isDark)
        let canvas = CALayer()
        canvas.frame = CGRect(x: 0, y: 0, width: bitmapSize.logicalWidth, height: bitmapSize.logicalHeight)
        let shape = CALayer()
        shape.frame = CGRect(origin: CGPoint(x: padding, y: padding), size: size)
        shape.contentsScale = scale
        shape.cornerRadius = appearance.cornerRadius
        shape.backgroundColor = isGlass ? palette.previewHandle : LoomTheme.rgb(0xFFFFFF)
        shape.borderColor = appearance.usesLightBorder ? LoomTheme.rgb(0xFFFFFF, appearance.borderAlpha) : LoomTheme.rgb(0x000000, appearance.borderAlpha)
        shape.borderWidth = appearance.borderWidth
        shape.shadowColor = LoomTheme.rgb(0x000000)
        shape.shadowOffset = CGSize(width: 0, height: ChartPreviewChrome.shadowOffsetY)
        shape.shadowRadius = ChartPreviewChrome.shadowRadius
        shape.shadowOpacity = appearance.shadowOpacity
        canvas.addSublayer(shape)
        canvas.render(in: context)

        let image = bitmap.makeImage()
        for handle in [leftHandleLayer, rightHandleLayer] {
            handle.contents = image
            handle.contentsScale = scale
        }
    }

    private func layoutSelectionChrome() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }

        let chrome = ChartPreviewLayout.selectionChrome(in: previewRect(), range: range, style: options.style)
        leftTintLayer.frame = chrome.leftTintFrame
        rightTintLayer.frame = chrome.rightTintFrame
        frameLayer.frame = chrome.frameRect
        updateHandleImage(size: chrome.handleSize)
        leftHandleLayer.frame = chrome.leftHandleFrame
        rightHandleLayer.frame = chrome.rightHandleFrame
    }

    func beginDrag(at point: CGPoint, clickCount: Int) -> ClosedRange<Double>? {
        guard let start = ChartPreviewInteraction.begin(at: point.x, in: previewRect(), range: range, clicks: clickCount, paged: isPaged, pageCount: pieData?.count) else { return nil }
        dragMode = start.drag
        if let next = start.range { setInteractiveRange(next) }
        return start.range
    }

    func continueDrag(to point: CGPoint) -> ClosedRange<Double>? {
        guard let dragMode, let next = ChartPreviewInteraction.continueDrag(dragMode, to: point.x, in: previewRect(), range: range, minRange: options.minRange, pageCount: pieData?.count) else { return nil }
        setInteractiveRange(next)
        return next
    }

    func endDrag() {
        dragMode = nil
    }

    func cursor(at point: CGPoint) -> NSCursor? {
        let pr = previewRect()
        guard pr.contains(point) else { return nil }
        switch ChartPreviewInteraction.hit(at: point.x, in: pr, range: range, paged: isPaged) {
        case .lowerHandle, .upperHandle: return .resizeLeftRight
        case .pan: return .openHand
        case .recenter: return .pointingHand
        }
    }
}
