import AppKit
import LoomCore

final class ChartLayer: LoomLayer {
    private final class HeaderLayer: CALayer {
        var layoutTitle: (() -> Void)?

        override func layoutSublayers() {
            super.layoutSublayers()
            let layoutTitle = self.layoutTitle
            self.layoutTitle = nil
            layoutTitle?()
        }
    }

    private static let plotQueue = DispatchQueue(label: "loom.chart-plot", qos: .userInteractive)

    private let dataCache = ChartDataCache()
    weak var chartRenderer: Renderer?
    private(set) var data: ChartData = .empty
    private(set) var chartType: ChartType = .line
    private(set) var options = ChartOptions()
    private(set) var palette = ChartPalette(theme: .light)
    private var theme: LoomTheme = .light
    weak var frameDriver: LoomFrameDriver?
    private var selection = ChartRangeSelection()
    private var configuredRange: Value = .null
    private var visibleMask: [Bool] = []
    private var interactiveVisibleOverride: [String]?

    private var pieZoom: PieZoomState?

    private(set) var hoveredIndex: Int?
    private(set) var hoveredPieSlice: Int?
    private var cachedPieSlices: [ChartPieSlice] = []
    private var zoomOutButtonFrame: CGRect = .zero

    private var motion = ChartMotion()
    private var scales: ChartScales?
    private var axisScaleHeight: CGFloat = 0
    private var leftTicks: [ChartYTick] = []
    private var rightTicks: [ChartYTick] = []
    private var hasRenderedOnce = false
    private var lastFrameTime: CFTimeInterval = 0
    private var stopFrames: (() -> Void)?

    private let headerLayer = HeaderLayer()
    private var titleLayer: CALayer?
    private var titleLaidOut = false
    private var zoomOutLayers: (button: CALayer, label: CALayer)?
    private let axesLayer = CALayer()
    private let baselineLayer = CALayer()
    private var gridLayers: [CALayer] = []
    private var leftTickLayers: [CALayer] = []
    private var rightTickLayers: [CALayer] = []
    private var xTickLayers: [CALayer] = []
    private var xTickIndices: [Int] = []
    private var xTickImages: [Int: (image: CGImage, size: CGSize)] = [:]
    private var xTickStyle: XTickStyle?
    private var lastYAxisKey: YAxisKey?
    private let plotLayer = CALayer()
    private var seriesShapes: [CAShapeLayer] = []
    private var areaGradients: [CAGradientLayer] = []
    private var areaMasks: [CAShapeLayer] = []
    private var highlights: [CAShapeLayer] = []
    private var pieLabelLayers: [CALayer] = []
    private var overlayLayer: CALayer?
    private var hoverLineLayer: CALayer?
    private var bulletLayers: [CAShapeLayer] = []
    private var tooltipLayer: CALayer?
    private var skeletonLayer: ChartSkeletonLayer?
    private var errorLayer: CALayer?

    private var plotGeometry = ChartPlotGeometry()
    private var plotState = ChartPlotState()
    private var seriesColors: [CGColor] = []

    private var viewport: ChartPlotViewport {
        ChartPlotViewport(range: effectiveRange, left: motion.left, right: motion.right, leftTicks: leftTicks, rightTicks: rightTicks)
    }
    private var lastPlotKey: ChartPlotKey?
    private var lastAxesKey: AxesKey?
    private var lastTooltipKey: TooltipKey?
    private(set) var plotRedraws = 0
    private(set) var axesRedraws = 0

    private struct AxesKey: Equatable {
        let plotRect: CGRect
        let range: ClosedRange<Double>
        let style: XTickStyle
    }

    private struct XTickStyle: Equatable {
        let format: ChartXFormat
        let themeIdentity: Int
        let space: CGColorSpace
        let scale: CGFloat
    }

    private struct YAxisKey: Equatable {
        let plotRect: CGRect
        let left: ClosedRange<Double>
        let right: ClosedRange<Double>?
        let leftTicks: [ChartYTick]
        let rightTicks: [ChartYTick]
        let type: ChartType
        let dualAxis: Bool
        let leftVisible: Bool
        let themeIdentity: Int
        let space: CGColorSpace
        let scale: CGFloat
        let currency: String
    }

    override func commonInit() {
        super.commonInit()
        delegate = LoomActionlessDelegate.shared
        for l in [headerLayer, axesLayer, baselineLayer, plotLayer] {
            l.delegate = LoomActionlessDelegate.shared
        }
        plotLayer.masksToBounds = true
        axesLayer.addSublayer(baselineLayer)
        addSublayer(plotLayer)
        addSublayer(axesLayer)
        addSublayer(headerLayer)
    }

    deinit {
        stopFrames?()
    }

    var isAnimating: Bool { stopFrames != nil }

    var isEffectivelyZoomed: Bool { options.zoomed || pieZoom != nil }

    var effectiveType: ChartType {
        if pieZoom != nil { return .pie }
        if options.style == .glassFill && chartType == .line { return .area }
        return chartType
    }

    var effectiveRange: ClosedRange<Double> {
        motion.range ?? targetRange
    }

    private var targetRange: ClosedRange<Double> { pieZoom?.range ?? selection.range }
    private var pieHover: ChartMotion.PieHover? {
        effectiveType == .pie ? ChartMotion.PieHover(sliceCount: cachedPieSlices.count, slice: hoveredPieSlice) : nil
    }
    private var leadingInterval: Double { effectiveType.usesTrailingBuckets ? data.stepInterval : 0 }
    private var plotXMin: Double { data.xMin - leadingInterval }

    func reset() {
        stopTicking()
        dataCache.clear()
        data = .empty
        chartType = .line
        options = ChartOptions()
        selection = ChartRangeSelection()
        configuredRange = .null
        motion = ChartMotion()
        frameDriver = nil
        removeAnimation(forKey: "chartTransition")
        visibleMask = []
        interactiveVisibleOverride = nil
        pieZoom = nil
        hoveredIndex = nil
        hoveredPieSlice = nil
        cachedPieSlices = []
        hasRenderedOnce = false
        invalidatePlot()
        plotGeometry = ChartPlotGeometry()
        lastPlotKey = nil
        invalidateAxes()
        lastTooltipKey = nil
        plotRedraws = 0
        axesRedraws = 0
        for s in seriesShapes { s.removeFromSuperlayer() }
        seriesShapes.removeAll()
        for gradient in areaGradients { gradient.removeFromSuperlayer() }
        areaGradients.removeAll()
        areaMasks.removeAll()
        for highlight in highlights { highlight.removeFromSuperlayer() }
        highlights.removeAll()
        seriesColors.removeAll()
        for l in pieLabelLayers { l.removeFromSuperlayer() }
        pieLabelLayers.removeAll()
        for b in bulletLayers { b.removeFromSuperlayer() }
        bulletLayers.removeAll()
        for l in gridLayers { l.removeFromSuperlayer() }
        gridLayers.removeAll()
        for l in leftTickLayers { l.removeFromSuperlayer() }
        leftTickLayers.removeAll()
        for l in rightTickLayers { l.removeFromSuperlayer() }
        rightTickLayers.removeAll()
        for l in xTickLayers { l.removeFromSuperlayer() }
        xTickLayers.removeAll()
        tooltipLayer?.removeFromSuperlayer()
        tooltipLayer = nil
        skeletonLayer?.stop()
        skeletonLayer?.removeFromSuperlayer()
        skeletonLayer = nil
        errorLayer?.removeFromSuperlayer()
        errorLayer = nil
        overlayLayer?.removeFromSuperlayer()
        overlayLayer = nil
        hoverLineLayer = nil
        headerLayer.layoutTitle = nil
        titleLayer?.removeFromSuperlayer()
        titleLayer = nil
        titleLaidOut = false
        zoomOutLayers?.button.removeFromSuperlayer()
        zoomOutLayers = nil
        zoomOutButtonFrame = .zero
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        let s = e.style
        self.theme = theme
        self.palette = ChartPalette(theme: theme)
        let nextData = chartRenderer?.resolveChartData(dataCache, x: s.axisX, series: s.series)
            ?? dataCache.resolve(x: s.axisX, series: s.series)
        let nextType = ChartType.parse(s.chartType)
        let nextOpts = ChartOptions.parse(s.chartOptions)
        configuredRange = s.chartRange
        let nextRange = ChartRange.parse(configuredRange, minRange: nextOpts.minRange)

        let previousRange = effectiveRange
        let change = ChartInteractiveModel(data: data, type: chartType, options: options, nextData: nextData, nextType: nextType,
                                           nextOptions: nextOpts, rendered: hasRenderedOnce, reduceMotion: ChartLayer.reduceMotion(),
                                           overrideIDs: &interactiveVisibleOverride)
        if change.changedData {
            pieZoom = nil
            clearHover()
            invalidateAxes()
            lastPlotKey = nil
            invalidatePlot()
            plotGeometry = ChartPlotGeometry()
        }
        selection.configure(nextRange, zoomed: nextOpts.zoomed, changedData: change.changedData)
        self.data = nextData
        self.chartType = nextType
        self.options = nextOpts
        seriesColors = nextData.series.enumerated().map { palette.seriesColor($0.element, index: $0.offset, theme: theme) }

        visibleMask = ChartInteractiveModel.visibility(s.chartVisible, overrideIDs: interactiveVisibleOverride, series: nextData.series)
        if change.reveal { animateTransition() }
        change.configureMotion(&motion, previous: previousRange, target: targetRange, pie: pieZoom != nil)
        syncTargets(animate: change.animate)
        autoreleasepool { renderNow() }
    }

    func updateRange(_ value: Value) {
        let previous = effectiveRange
        guard ChartInteractiveModel.updateRange(value, configured: &configuredRange, previous: previous, selection: &selection,
                                                options: options, pie: pieZoom != nil) else { return }
        let animate = ChartInteractiveModel.animates(options, rendered: hasRenderedOnce, reduceMotion: ChartLayer.reduceMotion())
        if animate { motion.startRange(from: previous) }
        syncTargets(animate: animate)
        renderNow()
    }

    func applyInteractiveRange(_ newRange: ClosedRange<Double>, dragging: Bool = false) {
        guard let change = ChartInteractiveModel.applyInteractiveRange(
            newRange, target: targetRange, motion: &motion, pieZoom: &pieZoom, selection: &selection, dragging: dragging,
            type: effectiveType, rendered: hasRenderedOnce, options: options, reduceMotion: ChartLayer.reduceMotion()
        ) else { return }
        if change.clearHover { clearHover() }
        syncTargets(animate: change.animate, syncWeights: false)
        if change.dragPlot {
            renderPlot(plotRect: plotRect(), offMain: true)
        } else {
            renderNow()
        }
    }

    func applyInteractiveVisible(_ ids: [String]) {
        visibleMask = ChartInteractiveModel.applyInteractiveVisible(ids, overrideIDs: &interactiveVisibleOverride, series: data.series)
        syncTargets(animate: ChartInteractiveModel.animates(options, rendered: hasRenderedOnce, reduceMotion: ChartLayer.reduceMotion()))
        renderNow()
    }

    override func layoutSublayers() {
        super.layoutSublayers()
        if bounds.width > 0 && bounds.height > 0 {
            renderNow()
        }
    }

    func hover(at point: CGPoint?) {
        guard let point, ChartHoverState.canHover(options: options, data: data) else {
            clearHover()
            return
        }
        let pr = plotRect()
        if effectiveType == .pie {
            let center = CGPoint(x: pr.width * 0.5, y: pr.height * 0.5)
            let radius = min(pr.width, pr.height) / 2
            let local = CGPoint(x: point.x - pr.minX, y: point.y - pr.minY)
            let slice = ChartMath.hitTestPie(point: local, center: center, radius: radius, slices: cachedPieSlices)
            if slice != hoveredPieSlice {
                hoveredPieSlice = slice
                hoveredIndex = nil
                if options.animated && !ChartLayer.reduceMotion() {
                    startTicking()
                } else {
                    motion.snapPie(to: ChartMotion.PieHover(sliceCount: cachedPieSlices.count, slice: slice))
                }
                renderPlotAndOverlay(plotRect: pr)
            }
            return
        }

        guard let hit = ChartHoverState.cartesian(at: point, plotRect: pr, type: effectiveType) else {
            clearHover()
            return
        }
        let redrawsBars = hit.redrawsBars
        let displayed = redrawsBars ? nil : plotState.presentedViewport
        let newIndex = hit.index(data: data, range: displayed?.range ?? effectiveRange,
                                 stepMidpointOffset: redrawsBars || effectiveType == .step && options.dualAxis, leadingInterval: leadingInterval)
        if newIndex != hoveredIndex {
            hoveredIndex = newIndex
            hoveredPieSlice = nil
            renderOverlayAndTooltip(plotRect: pr, viewport: displayed)
            if redrawsBars {
                renderPlot(plotRect: pr)
            }
        }
    }

    private func clearHover() {
        let hadHover = hoveredIndex != nil || hoveredPieSlice != nil
        hoveredIndex = nil
        hoveredPieSlice = nil
        guard hadHover else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        hoverLineLayer?.isHidden = true
        for b in bulletLayers { b.isHidden = true }
        tooltipLayer?.isHidden = true
        lastTooltipKey = nil
        CATransaction.commit()
        let pr = plotRect()
        if effectiveType == .bars || effectiveType == .stackedBars || effectiveType == .pie {
            if effectiveType == .pie && options.animated && !ChartLayer.reduceMotion() {
                startTicking()
            } else if effectiveType == .pie {
                motion.snapPie(to: ChartMotion.PieHover(sliceCount: cachedPieSlices.count, slice: nil))
            }
            renderPlot(plotRect: pr)
        }
    }

    enum ClickAction: Equatable {
        case none
        case zoomOut
        case zoom(x: Double, index: Int)
        case internalHandled
    }

    func click(at point: CGPoint) -> ClickAction {
        guard !options.loading, options.error.isEmpty, !data.isEmpty else { return .none }
        if isEffectivelyZoomed && zoomOutButtonFrame.insetBy(dx: -6, dy: -6).contains(point) {
            if pieZoom != nil {
                animateTransition()
                clearHover()
                pieZoom = nil
                if let e = owner {
                    ChartSiblings.find(from: e).preview?.endPieZoom()
                }
                syncTargets(animate: options.animated && !ChartLayer.reduceMotion())
                renderNow()
                return .internalHandled
            }
            return .zoomOut
        }

        let overTooltip = tooltipLayer.map { !$0.isHidden && $0.frame.contains(point) } ?? false
        if !overTooltip {
            hover(at: point)
        }

        if effectiveType == .percent && options.zoomToPie, let idx = hoveredIndex, idx < data.count {
            let window = ChartMath.pieZoomWindow(around: idx, count: data.count)
            let zoomData = ChartData(x: Array(data.x[window]), series: data.series.map { series in
                ChartSeries(id: series.id, name: series.name, color: series.color, darkColor: series.darkColor, values: Array(series.values[window]))
            })
            let newRange = ChartMath.pagedRange(index: idx - window.lowerBound, count: zoomData.count)
            animateTransition()
            motion.clearRange()
            pieZoom = PieZoomState(data: zoomData, range: newRange)
            hoveredIndex = nil
            if let e = owner {
                ChartSiblings.find(from: e).preview?.beginPieZoom(data: zoomData, range: newRange)
            }
            syncTargets(animate: options.animated && !ChartLayer.reduceMotion())
            renderNow()
            return .internalHandled
        }

        if options.zoomable && !isEffectivelyZoomed, let idx = hoveredIndex, idx < data.count {
            return .zoom(x: data.x[idx], index: idx)
        }
        return .none
    }

    func plotRect() -> CGRect {
        ChartHoverState.plotRect(in: bounds, header: options.header)
    }

    private func animateTransition() {
        guard options.animated && !ChartLayer.reduceMotion() else { return }
        let fade = CATransition()
        fade.type = .fade
        fade.duration = 0.22
        fade.timingFunction = CAMediaTimingFunction(name: .easeOut)
        add(fade, forKey: "chartTransition")
    }

    private func syncTargets(animate: Bool, syncWeights: Bool = true) {
        if syncWeights {
            motion.aimWeights(visible: visibleMask)
        }

        let height = plotRect().height
        axisScaleHeight = height
        let scales = ChartScales(data: data, type: effectiveType, options: options, visible: visibleMask,
                                 weights: motion.targetWeights, range: targetRange, plotHeight: height)
        if scales != self.scales {
            self.scales = scales
            leftTicks = scales.leftTicks
            rightTicks = scales.rightTicks
        }
        motion.aimScales(left: scales.left.range, right: scales.right?.range)

        if !animate || !hasRenderedOnce {
            motion.settle()
            stopTicking()
        } else if motion.isMoving(toward: targetRange, pie: pieHover) {
            startTicking()
        } else {
            snapAnimations()
        }
    }

    private func startTicking() {
        guard stopFrames == nil else { return }
        guard let frameDriver else {
            snapAnimations()
            return
        }
        lastFrameTime = CACurrentMediaTime()
        stopFrames = frameDriver.loomFrames(maxFps: 0) { [weak self] _ in
            self?.stepAnimation(now: CACurrentMediaTime())
        }
    }

    private func stopTicking() {
        stopFrames?()
        stopFrames = nil
    }

    private func snapAnimations() {
        motion.settle(pie: pieHover)
        stopTicking()
    }

    func stepAnimation(now: CFTimeInterval) {
        let elapsed = now - lastFrameTime
        lastFrameTime = now
        motion.advance(by: elapsed, toward: targetRange, pie: pieHover)
        if !motion.isMoving(toward: targetRange, pie: pieHover) { stopTicking() }
        renderNow()
    }

    private func renderNow() {
        guard bounds.width > 1 && bounds.height > 1 else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }

        if !options.error.isEmpty {
            showErrorState()
            return
        }
        errorLayer?.isHidden = true

        if options.loading {
            showSkeletonState()
            return
        }
        skeletonLayer?.stop()
        skeletonLayer?.isHidden = true

        headerLayer.isHidden = !options.header
        axesLayer.isHidden = false
        plotLayer.isHidden = false
        overlayLayer?.isHidden = false

        let pr = plotRect()
        if axisScaleHeight != pr.height { syncTargets(animate: false) }
        headerLayer.frame = CGRect(x: 0, y: 0, width: bounds.width, height: ChartHeaderLayout.height)
        axesLayer.frame = bounds
        let plotClip = pr.insetBy(dx: -ChartHoverState.sideInset, dy: -1)
        plotLayer.frame = plotClip
        plotLayer.bounds.origin = CGPoint(x: -ChartHoverState.sideInset, y: -1)
        overlayLayer?.frame = pr

        renderPlot(plotRect: pr)
        if !plotState.isRenderingCurrentEpoch {
            renderChrome(plotRect: pr, viewport: viewport)
        }
        hasRenderedOnce = true
    }

    private func showErrorState() {
        invalidatePlot()
        lastPlotKey = nil
        headerLayer.isHidden = true
        axesLayer.isHidden = true
        plotLayer.isHidden = true
        overlayLayer?.isHidden = true
        tooltipLayer?.isHidden = true
        skeletonLayer?.stop()
        skeletonLayer?.isHidden = true

        let layer = errorLayer ?? {
            let l = CALayer()
            l.delegate = LoomActionlessDelegate.shared
            addSublayer(l)
            errorLayer = l
            return l
        }()
        layer.isHidden = false
        let scale = max(1, contentsScale)
        if let rendered = ChartTextCache.label(options.error, size: 13, weight: .regular, color: palette.secondary, scale: scale, space: rasterSpace) {
            layer.contents = rendered.image
            layer.contentsScale = scale
            let w = min(bounds.width - 32, rendered.size.width)
            let h = rendered.size.height
            layer.frame = CGRect(x: floor((bounds.width - w) * 0.5), y: floor((bounds.height - h) * 0.5), width: w, height: h)
        }
    }

    private func showSkeletonState() {
        invalidatePlot()
        lastPlotKey = nil
        headerLayer.isHidden = true
        axesLayer.isHidden = true
        plotLayer.isHidden = true
        overlayLayer?.isHidden = true
        tooltipLayer?.isHidden = true

        let skel = skeletonLayer ?? {
            let s = ChartSkeletonLayer()
            addSublayer(s)
            skeletonLayer = s
            return s
        }()
        skel.isHidden = false
        skel.frame = bounds
        skel.contentsScale = max(1, contentsScale)
        skel.configure(seriesCount: max(1, options.skeletonSeries), palette: palette, animated: options.animated && !ChartLayer.reduceMotion())
    }

    private func renderHeaderTitle(range: ClosedRange<Double>, scale: CGFloat) {
        titleLaidOut = true
        let titleText = ChartHeaderLayout(options: options).title(data: data, range: range, type: effectiveType,
                                                                  pieDay: pieZoom.map { $0.data.x[$0.selectedIndex] })

        if let rendered = ChartTextCache.label(titleText, size: 14, weight: .bold, color: palette.text, scale: scale, space: rasterSpace) {
            let titleLayer = self.titleLayer ?? CALayer()
            if self.titleLayer == nil {
                titleLayer.delegate = LoomActionlessDelegate.shared
                headerLayer.insertSublayer(titleLayer, at: 0)
                self.titleLayer = titleLayer
            }
            titleLayer.isHidden = false
            titleLayer.contents = rendered.image
            titleLayer.contentsScale = scale
            titleLayer.frame = ChartHeaderLayout.titleFrame(width: bounds.width, size: rendered.size)
        } else {
            titleLayer?.isHidden = true
        }
    }

    private func renderHeader(range: ClosedRange<Double>) {
        headerLayer.isHidden = !options.header
        guard options.header else {
            headerLayer.layoutTitle = nil
            return
        }
        let scale = max(1, contentsScale)
        if titleLaidOut {
            renderHeaderTitle(range: range, scale: scale)
        } else {
            headerLayer.layoutTitle = { [weak self] in
                guard let self, self.options.error.isEmpty, !self.options.loading else { return }
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                self.renderHeaderTitle(range: range, scale: scale)
                CATransaction.commit()
            }
            headerLayer.setNeedsLayout()
        }
        if isEffectivelyZoomed {
            let header = ChartHeaderLayout(options: options)
            let label = header.zoomLabel
            let textColor = header.glass ? palette.text : palette.accent
            if let rendered = ChartTextCache.label(label, size: 12, weight: .semibold, color: textColor, scale: scale, space: rasterSpace) {
                let (zoomOutLayer, zoomOutTextLayer) = zoomOutLayers ?? makeZoomOutLayers()
                zoomOutLayer.isHidden = false
                let frames = ChartHeaderLayout.zoomFrames(size: rendered.size)
                zoomOutButtonFrame = frames.button
                zoomOutLayer.frame = frames.button
                zoomOutLayer.backgroundColor = header.glass ? palette.zoomOutBackground : nil
                zoomOutLayer.borderColor = header.glass ? palette.zoomOutBorder : nil
                zoomOutLayer.borderWidth = header.borderWidth
                zoomOutTextLayer.contents = rendered.image
                zoomOutTextLayer.contentsScale = scale
                zoomOutTextLayer.frame = frames.label
            }
        } else {
            zoomOutLayers?.button.isHidden = true
            zoomOutButtonFrame = .zero
        }
    }

    private func makeZoomOutLayers() -> (button: CALayer, label: CALayer) {
        let button = CALayer()
        button.delegate = LoomActionlessDelegate.shared
        button.cornerRadius = ChartHeaderLayout.buttonHeight / 2
        let label = CALayer()
        label.delegate = LoomActionlessDelegate.shared
        button.addSublayer(label)
        headerLayer.addSublayer(button)
        zoomOutLayers = (button, label)
        return (button, label)
    }

    private func invalidateAxes() {
        lastAxesKey = nil
        lastYAxisKey = nil
        xTickImages.removeAll(keepingCapacity: true)
    }

    private func renderAxes(plotRect pr: CGRect, viewport: ChartPlotViewport) {
        let type = effectiveType
        if type == .pie {
            guard lastAxesKey != nil || lastYAxisKey != nil else { return }
            invalidateAxes()
            baselineLayer.isHidden = true
            for layers in [gridLayers, leftTickLayers, rightTickLayers, xTickLayers] {
                for layer in layers { layer.isHidden = true }
            }
            return
        }

        let scale = max(1, contentsScale)
        let format = ChartMath.resolvedXFormat(options.xFormat, x: data.x, stepInterval: data.stepInterval)
        let style = XTickStyle(format: format, themeIdentity: theme.identity, space: rasterSpace, scale: scale)
        if style != xTickStyle {
            xTickStyle = style
            xTickImages.removeAll(keepingCapacity: true)
        }
        let xKey = AxesKey(plotRect: pr, range: viewport.range, style: style)
        let yKey = YAxisKey(plotRect: pr, left: viewport.left, right: viewport.right, leftTicks: viewport.leftTicks,
                           rightTicks: viewport.rightTicks, type: type, dualAxis: options.dualAxis,
                           leftVisible: visibleMask.first ?? true, themeIdentity: theme.identity, space: rasterSpace, scale: scale, currency: options.currency)
        guard xKey != lastAxesKey || yKey != lastYAxisKey else { return }
        axesRedraws += 1
        if yKey != lastYAxisKey {
            lastYAxisKey = yKey
            updateYAxis(yKey)
        }
        guard xKey != lastAxesKey else { return }
        lastAxesKey = xKey

        ChartMath.horizontalTickIndices(x: data.x, plotWidth: pr.width, sideInset: pr.minX, format: format,
                                        stepInterval: data.stepInterval, range: viewport.range, type: type, into: &xTickIndices)

        ensurePool(&xTickLayers, count: xTickIndices.count, parent: axesLayer)
        var usedCount = 0
        for index in xTickIndices {
            let value = data.x[index]
            let image = xTickImages[index] ?? ChartTextCache.label(ChartMath.formatXLabel(value, format: format), size: 11, weight: .regular,
                                                                 color: palette.secondary, scale: scale, space: rasterSpace)
            guard let image else { continue }
            if xTickImages.count >= 128 { xTickImages.removeAll(keepingCapacity: true) }
            xTickImages[index] = image
            let layer = xTickLayers[usedCount]
            layer.isHidden = false
            layer.contents = image.image
            layer.contentsScale = scale
            layer.frame = ChartAxisLayout.xTickLabelFrame(
                value: value,
                plotXMin: plotXMin,
                xMax: data.xMax,
                visibleRange: viewport.range,
                plotRect: pr,
                labelSize: image.size
            )
            usedCount += 1
        }
        for i in usedCount..<xTickLayers.count { xTickLayers[i].isHidden = true }
    }

    private func updateYAxis(_ axis: YAxisKey) {
        let pr = axis.plotRect
        let paint = ChartAxisPaint(type: axis.type, dualAxis: axis.dualAxis, seriesCount: seriesColors.count)
        let gridColor = palette[paint.grid]
        let active = ChartAxisLayout.activeGridTicks(
            leftTicks: axis.leftTicks,
            leftRange: axis.left,
            rightTicks: axis.rightTicks,
            rightRange: axis.right,
            dualAxis: axis.dualAxis,
            leftVisible: axis.leftVisible
        )
        let grid = ChartAxisLayout.gridFrames(ticks: active.ticks, range: active.range, plotRect: pr, scale: axis.scale)
        while gridLayers.count < grid.lines.count {
            let layer = CALayer()
            layer.delegate = LoomActionlessDelegate.shared
            axesLayer.insertSublayer(layer, below: baselineLayer)
            gridLayers.append(layer)
        }
        for (index, frame) in grid.lines.enumerated() {
            let layer = gridLayers[index]
            layer.isHidden = false
            layer.backgroundColor = gridColor
            layer.frame = frame
        }
        for i in grid.lines.count..<gridLayers.count { gridLayers[i].isHidden = true }
        baselineLayer.isHidden = false
        baselineLayer.backgroundColor = palette[paint.baseline]
        baselineLayer.frame = grid.baseline

        let leftColor = paint.leftSeries.map { seriesColors[$0] } ?? palette.secondary
        let rightColor = paint.rightSeries.map { seriesColors[$0] } ?? palette.secondary
        updateVerticalTickLayers(&leftTickLayers, ticks: axis.leftTicks, range: axis.left, color: leftColor, currency: axis.currency, plotRect: pr, scale: axis.scale, rightAligned: false)
        updateVerticalTickLayers(&rightTickLayers, ticks: axis.rightTicks, range: axis.right ?? axis.left, color: rightColor, currency: "", plotRect: pr, scale: axis.scale, rightAligned: true)
    }

    private func updateVerticalTickLayers(
        _ layers: inout [CALayer],
        ticks: [ChartYTick],
        range: ClosedRange<Double>,
        color: CGColor,
        currency: String,
        plotRect: CGRect,
        scale: CGFloat,
        rightAligned: Bool
    ) {
        ensurePool(&layers, count: ticks.count, parent: axesLayer)
        for (index, tick) in ticks.enumerated() {
            let layer = layers[index]
            guard let label = ChartTextCache.label(tick.label, size: 11, weight: .regular, color: color, scale: scale, space: rasterSpace, currencyIcon: currency),
                  let frame = ChartAxisLayout.yTickLabelFrame(value: tick.value, range: range, plotRect: plotRect, labelSize: label.size, rightAligned: rightAligned) else {
                layer.isHidden = true
                continue
            }
            layer.isHidden = false
            layer.contents = label.image
            layer.contentsScale = scale
            layer.frame = frame
        }
        for index in ticks.count..<layers.count { layers[index].isHidden = true }
    }

    private func renderPlotAndOverlay(plotRect pr: CGRect) {
        renderPlot(plotRect: pr)
        renderOverlayAndTooltip(plotRect: pr)
    }

    private func renderChrome(plotRect pr: CGRect, viewport: ChartPlotViewport) {
        renderHeader(range: viewport.range)
        renderAxes(plotRect: pr, viewport: viewport)
        renderOverlayAndTooltip(plotRect: pr, viewport: viewport)
    }

    private func invalidatePlot() {
        plotState.invalidatePlot()
    }

    private func presentPlot(_ paths: [ChartPlotPath], request: ChartPlotRequest) {
        plotState.markPresented(request.viewport)
        let plan = request.plan
        let frame = plan.frame
        ensureShapePool(&seriesShapes, count: paths.count, parent: plotLayer)
        for index in paths.count..<seriesShapes.count { seriesShapes[index].isHidden = true }

        if plan.hasArea { ensureAreaPool(count: paths.count) }
        if plan.hasHighlight { ensureShapePool(&highlights, count: paths.count, parent: plotLayer) }
        for index in plan.visibleAreaCount(pathCount: paths.count)..<areaGradients.count { areaGradients[index].isHidden = true }
        for index in plan.visibleHighlightCount(pathCount: paths.count)..<highlights.count { highlights[index].isHidden = true }
        for (index, part) in paths.enumerated() {
            let color = seriesColors[part.seriesIndex]
            let shape = seriesShapes[index]
            shape.isHidden = false
            shape.frame = frame
            shape.path = part.path
            shape.fillColor = part.stroke ? nil : color
            shape.strokeColor = part.stroke ? color : nil
            if part.stroke {
                let step = plan.strokeStyle == .step
                shape.lineWidth = ChartPlotPresentationPlan.strokeWidth
                shape.lineJoin = step ? .miter : .round
                shape.lineCap = step ? .butt : .round
            }
            shape.opacity = plan.seriesOpacity(forSeries: part.seriesIndex)

            if plan.hasArea {
                let gradient = areaGradients[index]
                gradient.isHidden = part.underlay == nil
                if let underlay = part.underlay {
                    gradient.frame = frame
                    gradient.colors = [color.copy(alpha: ChartPlotPresentationPlan.areaTopAlpha) ?? color, color.copy(alpha: 0) ?? color]
                    gradient.opacity = plan.areaOpacity(forSeries: part.seriesIndex)
                    let mask = areaMasks[index]
                    mask.frame = frame
                    mask.path = underlay
                }
            }
            if plan.hasHighlight {
                let shape = highlights[index]
                shape.isHidden = part.highlight == nil
                if let highlight = part.highlight {
                    shape.frame = frame
                    shape.path = highlight
                    shape.fillColor = color
                }
            }
        }
        plotRedraws += 1
    }

    private func drawPendingPlot() {
        guard let job = plotState.beginRender() else { return }
        let geometry = plotGeometry
        Self.plotQueue.async { [weak self] in
            let paths = autoreleasepool { geometry.makePaths(job.request.drawing) }
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                if self.plotState.finishRender(epoch: job.epoch) {
                    self.presentPlot(paths, request: job.request)
                    self.renderChrome(plotRect: job.request.rect, viewport: job.request.viewport)
                }
                CATransaction.commit()
                self.drawPendingPlot()
            }
        }
    }

    private func renderPlot(plotRect pr: CGRect, offMain: Bool = false) {
        let type = effectiveType
        let series = data.series
        guard !data.isEmpty, pr.width > 1, pr.height > 1 else {
            for s in seriesShapes { s.isHidden = true }
            for gradient in areaGradients { gradient.isHidden = true }
            for highlight in highlights { highlight.isHidden = true }
            invalidatePlot()
            lastPlotKey = nil
            for l in pieLabelLayers { l.isHidden = true }
            return
        }

        let scale = max(1, contentsScale)
        let key = ChartPlotKey(
            size: pr.size,
            scale: scale,
            type: type,
            dualAxis: options.dualAxis,
            style: options.style,
            range: effectiveRange,
            left: motion.left,
            right: motion.right,
            weights: motion.weights,
            piePopStamp: ChartPlotKey.quantizedStamp(motion.piePop),
            hoveredIndex: hoveredIndex,
            themeIdentity: theme.identity,
            dataCount: data.count,
            seriesCount: series.count
        )
        guard key != lastPlotKey else { return }
        lastPlotKey = key

        if type == .pie {
            invalidatePlot()
            for gradient in areaGradients { gradient.isHidden = true }
            for highlight in highlights { highlight.isHidden = true }
            renderPiePlot(plotRect: pr, scale: scale)
            plotRedraws += 1
            return
        }

        for label in pieLabelLayers { label.isHidden = true }
        cachedPieSlices = []

        let viewport = viewport
        let plan = ChartPlotPresentationPlan(
            data: data,
            type: type,
            size: pr.size,
            scale: scale,
            viewport: viewport,
            weights: motion.weights,
            hoveredIndex: hoveredIndex
        )
        let request = ChartPlotRequest(plan: plan, rect: pr, viewport: viewport)
        if offMain {
            plotState.queue(request)
            drawPendingPlot()
        } else {
            invalidatePlot()
            let geometry = plotState.isRendering ? ChartPlotGeometry() : plotGeometry
            presentPlot(geometry.makePaths(plan.drawing), request: request)
        }
    }

    private func renderPiePlot(plotRect pr: CGRect, scale: CGFloat) {
        let slices = ChartMath.pieSlices(data: pieZoom?.data ?? data, visible: visibleMask, weights: motion.weights, range: effectiveRange, selectedIndex: pieZoom?.selectedIndex)
        cachedPieSlices = slices
        motion.fitPie(to: ChartMotion.PieHover(sliceCount: slices.count, slice: hoveredPieSlice))
        ensureShapePool(&seriesShapes, count: slices.count, parent: plotLayer)
        ensurePool(&pieLabelLayers, count: slices.count, parent: plotLayer)

        let layout = ChartPieLayout(size: pr.size)
        for (i, slice) in slices.enumerated() {
            let sector = layout.sector(slice, sliceCount: slices.count, pop: i < motion.piePop.count ? motion.piePop[i] : 0)
            let path = CGMutablePath()
            path.move(to: sector.center)
            path.addArc(center: sector.center, radius: layout.sliceRadius, startAngle: CGFloat(slice.startAngle), endAngle: CGFloat(slice.endAngle), clockwise: false)
            path.closeSubpath()

            let shape = seriesShapes[i]
            shape.isHidden = false
            shape.frame = CGRect(origin: .zero, size: pr.size)
            shape.path = path
            shape.fillColor = palette.seriesColor(data.series[slice.seriesIndex], index: slice.seriesIndex, theme: theme)
            shape.strokeColor = nil
            shape.opacity = 1

            let labelLayer = pieLabelLayers[i]
            if let label = sector.label,
               let img = ChartTextCache.label(slice.percentText, size: label.fontSize, weight: .bold, color: LoomTheme.rgb(0xFFFFFF), scale: scale, space: rasterSpace) {
                labelLayer.isHidden = false
                labelLayer.contents = img.image
                labelLayer.contentsScale = scale
                labelLayer.frame = CGRect(x: floor(label.center.x - img.size.width * 0.5), y: floor(label.center.y - img.size.height * 0.5),
                                          width: img.size.width, height: img.size.height)
            } else {
                labelLayer.isHidden = true
            }
        }
        for i in slices.count..<seriesShapes.count { seriesShapes[i].isHidden = true }
        for i in slices.count..<pieLabelLayers.count { pieLabelLayers[i].isHidden = true }
    }

    private func renderOverlayAndTooltip(plotRect pr: CGRect, viewport displayed: ChartPlotViewport? = nil) {
        let viewport = displayed ?? viewport
        let type = effectiveType
        if type == .pie {
            hoverLineLayer?.isHidden = true
            for b in bulletLayers { b.isHidden = true }
            guard let sliceIdx = hoveredPieSlice, cachedPieSlices.indices.contains(sliceIdx) else {
                tooltipLayer?.isHidden = true
                return
            }
            let slice = cachedPieSlices[sliceIdx]
            renderTooltip(index: slice.seriesIndex, pieSum: slice.sum, anchorX: pr.width / 4, plotRect: pr)
            return
        }

        guard let overlay = ChartPlotOverlay(
            data: data,
            type: type,
            dualAxis: options.dualAxis,
            visibleMask: visibleMask,
            hoveredIndex: hoveredIndex,
            plotRect: pr,
            viewport: viewport
        ) else {
            hoverLineLayer?.isHidden = true
            for b in bulletLayers { b.isHidden = true }
            tooltipLayer?.isHidden = true
            return
        }

        if let crosshairFrame = overlay.crosshairFrame {
            let hoverLineLayer = self.hoverLineLayer ?? makeHoverLine(plotRect: pr)
            hoverLineLayer.isHidden = false
            hoverLineLayer.backgroundColor = palette.hoverLine
            hoverLineLayer.frame = crosshairFrame
        } else {
            hoverLineLayer?.isHidden = true
        }

        if !overlay.bullets.isEmpty, let overlayLayer {
            ensureShapePool(&bulletLayers, count: overlay.bullets.count, parent: overlayLayer)
            let ellipse = CGRect(origin: .zero, size: CGSize(width: ChartPlotOverlay.bulletDiameter, height: ChartPlotOverlay.bulletDiameter))
            for (index, bullet) in overlay.bullets.enumerated() {
                let b = bulletLayers[index]
                let s = data.series[bullet.seriesIndex]
                b.isHidden = false
                b.frame = bullet.frame
                b.path = CGPath(ellipseIn: ellipse, transform: nil)
                b.fillColor = palette.card
                b.strokeColor = palette.seriesColor(s, index: bullet.seriesIndex, theme: theme)
                b.lineWidth = ChartPlotOverlay.bulletLineWidth
            }
        } else {
            for b in bulletLayers { b.isHidden = true }
        }

        renderTooltip(index: overlay.hoveredIndex, anchorX: pr.minX + overlay.x, plotRect: pr)
    }

    private func makeHoverLine(plotRect: CGRect) -> CALayer {
        let overlay = CALayer()
        overlay.delegate = LoomActionlessDelegate.shared
        overlay.frame = plotRect
        insertSublayer(overlay, below: headerLayer)
        overlayLayer = overlay

        let line = CALayer()
        line.delegate = LoomActionlessDelegate.shared
        overlay.addSublayer(line)
        hoverLineLayer = line
        return line
    }

    private func renderTooltip(index: Int, pieSum: Double = 0, anchorX: CGFloat, plotRect pr: CGRect) {
        let scale = max(1, contentsScale)
        let tKey = TooltipKey(
            index: index,
            pieSum: pieSum,
            type: effectiveType,
            zoomable: options.zoomable || (effectiveType == .percent && options.zoomToPie),
            zoomed: isEffectivelyZoomed,
            currency: options.currency,
            rate: options.rate,
            visibleMask: visibleMask,
            themeIdentity: theme.identity,
            scale: scale
        )
        let tip = tooltipLayer ?? {
            let l = CALayer()
            l.delegate = LoomActionlessDelegate.shared
            l.zPosition = 20
            l.shadowColor = LoomTheme.rgb(0x000000)
            l.shadowOpacity = palette.tooltipShadowOpacity
            l.shadowRadius = 8
            l.shadowOffset = CGSize(width: 0, height: 2)
            addSublayer(l)
            tooltipLayer = l
            return l
        }()
        var size = tip.bounds.size
        if tKey != lastTooltipKey {
            lastTooltipKey = tKey
            let rendered = drawTooltipBitmap(tKey)
            tip.contents = rendered?.image
            tip.contentsScale = scale
            size = rendered?.size ?? .zero
        }
        tip.isHidden = tip.contents == nil
        guard !tip.isHidden else { return }
        let x = ChartTooltipLayout.originX(anchor: anchorX, width: size.width, containerWidth: bounds.width)
        tip.frame = CGRect(x: floor(x * scale) / scale, y: pr.minY + 5, width: size.width, height: size.height)
    }

    private func drawTooltipBitmap(_ key: TooltipKey) -> (image: CGImage, size: CGSize)? {
        let content = key.type == .pie
            ? ChartTooltip(data: data, options: options, zoomed: key.zoomed, pieSeries: key.index, sum: key.pieSum)
            : ChartTooltip(data: data, type: key.type, options: options, visible: visibleMask, zoomed: key.zoomed, index: key.index)
        guard let content else { return nil }
        let isGlass = options.style.isGlass
        let rowFont = ChartTextCache.font(size: 12, weight: .regular)
        let valueFont = isGlass ? LoomFont.monospacedDigitSystemFont(ofSize: 12, weight: .bold) : ChartTextCache.font(size: 12, weight: .bold)
        let rowColor = isGlass ? palette.text.copy(alpha: 0.75) ?? palette.text : palette.secondary
        let titleColor = isGlass ? palette.text : palette.secondary

        func valueWidth(_ text: String) -> CGFloat {
            ceil((text as NSString).size(withAttributes: [.font: valueFont]).width)
        }
        let valueWidths = content.rows.map { valueWidth($0.value) }
        let layout = ChartTooltipLayout(content, glass: isGlass, titleWidth: valueWidth(content.title),
                                        labelWidths: content.rows.map { ChartTextCache.measureWidth($0.label, size: 12, weight: .regular) },
                                        valueWidths: valueWidths)
        let width = layout.size.width
        let height = layout.size.height

        let pw = Int(ceil(width * key.scale))
        let ph = Int(ceil(height * key.scale))
        guard pw > 0, ph > 0, let bitmap = LoomBitmap(width: pw, height: ph, space: rasterSpace) else { return nil }
        let ctx = bitmap.context
        ctx.translateBy(x: 0, y: CGFloat(ph))
        ctx.scaleBy(x: key.scale, y: -key.scale)

        let rect = CGRect(x: 0.5, y: 0.5, width: width - 1, height: height - 1)
        let bgPath = CGPath(roundedRect: rect, cornerWidth: layout.cornerRadius, cornerHeight: layout.cornerRadius, transform: nil)
        ctx.setFillColor(palette.tooltipBackground)
        ctx.addPath(bgPath)
        ctx.fillPath()
        ctx.setStrokeColor(palette.tooltipBorder)
        ctx.setLineWidth(1)
        ctx.addPath(bgPath)
        ctx.strokePath()

        func drawText(_ s: String, font: LoomFont, color: CGColor, x: CGFloat, y: CGFloat) {
            ChartTextCache.draw(s, font: font, color: color, in: ctx, at: CGPoint(x: x, y: y))
        }

        let titleBaseline = layout.titleY + ChartTooltipLayout.baseline
        if !content.title.isEmpty {
            drawText(content.title, font: valueFont, color: titleColor, x: layout.titleX, y: titleBaseline)
        }
        if content.showsArrow {
            drawText("›", font: valueFont, color: palette.secondary, x: layout.arrowX, y: titleBaseline)
        }
        for (index, row) in content.rows.enumerated() {
            let y = layout.rowY(index)
            let baseline = y + ChartTooltipLayout.baseline
            let color: CGColor
            switch row.tone {
            case let .series(series): color = palette.seriesColor(data.series[series], index: series, theme: theme)
            case .text: color = palette.text
            }
            if !row.share.isEmpty {
                drawText(row.share, font: valueFont, color: rowColor, x: layout.shareTrailing - valueWidth(row.share), y: baseline)
            }
            drawText(row.label, font: rowFont, color: rowColor, x: layout.labelX, y: baseline)
            let valueX = layout.valueTrailing - valueWidths[index]
            if !row.currency.isEmpty {
                ChartTextCache.drawCurrencyIcon(row.currency, in: ctx, origin: CGPoint(x: valueX - ChartTooltipLayout.currencyAdvance, y: y + 4), color: color)
            }
            drawText(row.value, font: valueFont, color: color, x: valueX, y: baseline)
        }
        guard let image = bitmap.makeImage() else { return nil }
        return (image, layout.size)
    }

    private func ensureAreaPool(count: Int) {
        while areaGradients.count < count {
            let gradient = CAGradientLayer()
            gradient.delegate = LoomActionlessDelegate.shared
            gradient.startPoint = CGPoint(x: 0.5, y: 0)
            gradient.endPoint = CGPoint(x: 0.5, y: 1)
            let mask = CAShapeLayer()
            mask.delegate = LoomActionlessDelegate.shared
            mask.fillColor = LoomTheme.rgb(0xFFFFFF)
            gradient.mask = mask
            plotLayer.insertSublayer(gradient, at: 0)
            areaGradients.append(gradient)
            areaMasks.append(mask)
        }
    }

    private func ensureShapePool(_ pool: inout [CAShapeLayer], count: Int, parent: CALayer) {
        while pool.count < count {
            let s = CAShapeLayer()
            s.delegate = LoomActionlessDelegate.shared
            parent.addSublayer(s)
            pool.append(s)
        }
        for i in count..<pool.count { pool[i].isHidden = true }
    }


    private func ensurePool(_ pool: inout [CALayer], count: Int, parent: CALayer) {
        while pool.count < count {
            let l = CALayer()
            l.delegate = LoomActionlessDelegate.shared
            parent.addSublayer(l)
            pool.append(l)
        }
    }

    static func reduceMotion() -> Bool {
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    }
}

final class ChartSkeletonLayer: CALayer {
    private let shimmer = CAGradientLayer()
    private let maskShape = CAShapeLayer()
    private var lastKey: ChartSkeletonLayout?

    override init() {
        super.init()
        delegate = LoomActionlessDelegate.shared
        shimmer.delegate = LoomActionlessDelegate.shared
        maskShape.delegate = LoomActionlessDelegate.shared
        shimmer.startPoint = CGPoint(x: 0, y: 0.5)
        shimmer.endPoint = CGPoint(x: 1, y: 0.5)
        shimmer.locations = [0, 0.5, 1]
        shimmer.mask = maskShape
        addSublayer(shimmer)
    }

    override init(layer: Any) {
        super.init(layer: layer)
    }

    required init?(coder: NSCoder) { nil }

    func configure(seriesCount: Int, palette: ChartPalette, animated: Bool) {
        let key = ChartSkeletonLayout(size: bounds.size, seriesCount: seriesCount, isDark: palette.isDark, animated: animated)
        guard lastKey != key else { return }
        lastKey = key

        shimmer.frame = bounds
        maskShape.frame = bounds
        shimmer.colors = [palette.skeletonBase, palette.skeletonShine, palette.skeletonBase]

        let path = CGMutablePath()
        key.roundedRects(width: bounds.width, measureTextWidth: { ChartTextCache.measureWidth($0, size: 14, weight: .medium) }) { rect, radius in
            path.addRoundedRect(in: rect, cornerWidth: radius, cornerHeight: radius)
        }
        maskShape.path = path
        maskShape.fillColor = LoomTheme.rgb(0xFFFFFF)

        shimmer.removeAnimation(forKey: "chartShimmer")
        if animated {
            let anim = CABasicAnimation(keyPath: "locations")
            anim.fromValue = [-1.0, -0.5, 0.0]
            anim.toValue = [1.0, 1.5, 2.0]
            anim.duration = 1.35
            anim.repeatCount = .infinity
            shimmer.add(anim, forKey: "chartShimmer")
        }
    }

    func stop() {
        lastKey = nil
        shimmer.removeAnimation(forKey: "chartShimmer")
    }
}

extension LoomActionlessDelegate {
    static func layer() -> CALayer {
        let layer = CALayer()
        layer.delegate = shared
        return layer
    }
}
