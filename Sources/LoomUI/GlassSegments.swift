import AppKit
import LoomCore

final class SegmentsBox {
    struct Key: Equatable {
        let titles: [String]
        let icons: [[String]]
        let compact: Bool
        let compactStyle: LoomCompactSegmentStyle?
    }

    let key: Key
    let boxes: [TextBox]
    let sizes: [CGSize]

    var overlappingFrames: [CGRect] {
        let height = key.compact ? LoomSegmentsGeometry.compactHeight : LoomSegmentsGeometry.height
        return LoomSegmentsGeometry.overlappingFrames(labelWidths: sizes.map { $0.width }, height: height)
    }

    var hasIcons: Bool { key.icons.contains { !$0.isEmpty } }

    init(key: Key, boxes: [TextBox]) {
        self.key = key
        self.boxes = boxes
        self.sizes = boxes.enumerated().map { index, box in
            LoomSegmentsGeometry.itemSize(text: box.size, iconCount: key.icons.indices.contains(index) ? key.icons[index].count : 0)
        }
    }
}

extension TextSystem {
    func segmentsBox(_ e: Element) -> SegmentsBox {
        let options = LoomSegmentOption.read(e.style.steps)
        let style = e.style
        let compactStyle = style.compact && !style.overlapping && style.backdrop == .null && options.allSatisfy(\.icons.isEmpty)
            ? theme.compactSegmentStyle : nil
        let key = SegmentsBox.Key(titles: options.map(\.title), icons: options.map(\.icons), compact: style.compact, compactStyle: compactStyle)
        if let b = e.textLayout as? SegmentsBox, b.key == key { return b }
        var font = e.effectiveFont
        font.style = nil
        font.monospaced = nil
        font.digits = nil
        font.lineHeightBits = 0
        font.size = compactStyle?.fontSize ?? (key.compact ? 13 : 14)
        font.weight = "medium"
        let boxes = key.titles.map { box(for: TextKey(text: $0, font: font, lineLimit: 1, align: .start, strike: false, underline: false)) }
        let b = SegmentsBox(key: key, boxes: boxes)
        e.textLayout = b
        return b
    }
}

enum LoomSegmentsTransition: Equatable {
    case immediate
    case easeOut(TimeInterval)
    case spring(TimeInterval)

    var lens: LoomLensAnimation {
        switch self {
        case .immediate, .easeOut: return .immediate
        case let .spring(d): return .spring(duration: d)
        }
    }
}

public enum LoomSegmentsLens {
    public static var enabled: () -> Bool = { !NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency }
}

final class LoomSelectionLens {
    static let growDuration: TimeInterval = 0.3
    static let travelDelay: TimeInterval = 0.1
    static let travelDuration: TimeInterval = 0.4
    static let minimumLift: TimeInterval = 0.35
    static let dropDuration: TimeInterval = 0.45
    static let restingBlurRadius: CGFloat = 16

    static var reduceMotion: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    private struct Request {
        let selection: CGRect?
        let sources: [CALayer]
    }

    private(set) var layers: LoomLensLayers?
    var now: () -> CFTimeInterval = { CACurrentMediaTime() }
    var schedule: (TimeInterval, DispatchWorkItem) -> Void = { DispatchQueue.main.asyncAfter(deadline: .now() + $0, execute: $1) }
    private unowned let host: CALayer
    private unowned let selection: CALayer
    private var requestedMode: Bool?
    private var request: Request?
    private var liftStartedAt: CFTimeInterval?
    private var restingSelection: CGRect?
    private var travel: DispatchWorkItem?
    private var drop: DispatchWorkItem?
    var scale: CGFloat = 2

    init(host: CALayer, selection: CALayer) {
        self.host = host
        self.selection = selection
    }

    deinit {
        travel?.cancel()
        drop?.cancel()
    }

    var contentLayer: CALayer? { layers?.content }
    var liftsOnPress: Bool { layers != nil && !Self.reduceMotion() }
    var isLifted: Bool { liftStartedAt != nil }
    var hasPending: Bool { travel != nil || drop != nil }

    @discardableResult
    func updateMode(content: [CALayer], permitsLens: Bool = true) -> Bool {
        let enabled = permitsLens && LoomLensLayers.available && LoomSegmentsLens.enabled()
        guard requestedMode != enabled else { return false }
        requestedMode = enabled
        settle()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if let layers {
            layers.reset()
            for l in content { host.insertSublayer(l, below: layers.root) }
            layers.root.removeFromSuperlayer()
            self.layers = nil
        }
        if enabled, let lens = LoomLensLayers.make() {
            layers = lens
            host.addSublayer(lens.root)
            lens.layoutHost(host.bounds)
            for l in content { lens.content.addSublayer(l) }
        }
        selection.removeAnimation(forKey: "opacity")
        selection.opacity = layers == nil ? 1 : 0
        CATransaction.commit()
        return true
    }

    func update(selection frame: CGRect?, lifted: Bool, sources: [CALayer], transition: LoomSegmentsTransition) {
        request = Request(selection: frame, sources: sources)
        let opacity: Float = layers == nil ? 1 : 0
        if selection.opacity != opacity {
            selection.removeAnimation(forKey: "opacity")
            selection.opacity = opacity
        }
        guard layers != nil else { return }
        if LoomMetalGlass.usable {
            let lift = lifted && liftsOnPress
            liftStartedAt = lift ? (liftStartedAt ?? now()) : nil
            travel?.cancel()
            travel = nil
            drop?.cancel()
            drop = nil
            render(selection: frame, lifted: lift, animation: .spring(duration: 0.34))
            return
        }
        if lifted && liftsOnPress {
            drop?.cancel()
            drop = nil
            if liftStartedAt == nil {
                liftStartedAt = now()
                if let resting = restingSelection, let target = frame, abs(resting.midX - target.midX) > 1 {
                    render(selection: resting, lifted: true, animation: .spring(duration: Self.growDuration))
                    let travel = DispatchWorkItem { [weak self] in
                        guard let self else { return }
                        self.travel = nil
                        if self.liftStartedAt != nil {
                            self.render(selection: self.request?.selection, lifted: true, animation: .spring(duration: Self.travelDuration))
                        }
                    }
                    self.travel = travel
                    schedule(Self.travelDelay, travel)
                    return
                }
            }
            if travel != nil { return }
            render(selection: frame, lifted: true, animation: transition.lens)
            return
        }
        if let started = liftStartedAt {
            let remaining = Self.minimumLift - (now() - started)
            if remaining > 0 {
                if drop != nil { return }
                if travel == nil {
                    render(selection: frame, lifted: true, animation: .spring(duration: Self.travelDuration))
                }
                let drop = DispatchWorkItem { [weak self] in
                    guard let self else { return }
                    self.drop = nil
                    self.liftStartedAt = nil
                    self.render(selection: self.request?.selection, lifted: false, animation: .spring(duration: Self.dropDuration))
                }
                self.drop = drop
                schedule(remaining, drop)
                return
            }
            travel?.cancel()
            travel = nil
            liftStartedAt = nil
            render(selection: frame, lifted: false, animation: transition == .immediate ? .spring(duration: Self.dropDuration) : transition.lens)
            return
        }
        render(selection: frame, lifted: false, animation: transition.lens)
    }

    func render(selection frame: CGRect?, lifted: Bool, animation: LoomLensAnimation) {
        guard let layers, let request else { return }
        layers.layoutHost(host.bounds)
        guard var frame, frame.width > 0, frame.height > 0 else {
            layers.reset()
            return
        }
        if lifted {
            frame = frame.insetBy(dx: -10, dy: -8)
        } else {
            restingSelection = frame
        }
        let sources = request.sources.map { l -> LoomLensSource in
            LoomLensSource(layer: l, frame: l.frame, bounds: l.bounds, magnificationCenter: CGPoint(x: l.frame.midX, y: l.frame.midY))
        }
        layers.update(lensFrame: frame, progress: lifted ? 1 : 0, backingScale: scale, animation: animation, restingBlurRadius: Self.restingBlurRadius, restingTint: selection.backgroundColor, sources: sources)
    }

    private func settle() {
        travel?.cancel()
        travel = nil
        drop?.cancel()
        drop = nil
        liftStartedAt = nil
        restingSelection = nil
    }

    func reset() {
        settle()
        layers?.reset()
    }
}

struct SegmentsWheelLatch {
    enum Axis {
        case horizontal
        case vertical
    }

    static let decision: CGFloat = 4
    weak var layer: SegmentsLayer?
    var axis: Axis?
    var travel: CGPoint = .zero
    var buffered: [NSEvent] = []

    init(layer: SegmentsLayer) {
        self.layer = layer
    }
}

final class SegmentsLayer: LoomLayer {
    final class Accessory {
        final class Icon {
            let layer = LoomLensLayers.plain()
            let name: String
            var scale: CGFloat = 0
            var generation = 0
            var request: LoomImageRequest?
            var animatesIn = false

            init(name: String) {
                self.name = name
                layer.contentsGravity = .resizeAspect
                layer.anchorPoint = CGPoint(x: 0.5, y: 0.5)
            }

            func cancel() {
                generation += 1
                request?.cancel()
                request = nil
            }

            deinit {
                request?.cancel()
            }
        }

        let text = LoomLensLayers.plain()
        var icons: [Icon] = []

        init() {
            text.contentsGravity = .center
        }

        static func pop(_ layer: CALayer, from: Float, to: Float, duration: CFTimeInterval) {
            let alpha = CABasicAnimation(keyPath: "opacity")
            alpha.fromValue = from
            alpha.toValue = to
            let scale = CABasicAnimation(keyPath: "transform.scale")
            scale.fromValue = from == 0 ? 0.01 : 1
            scale.toValue = to == 0 ? 0.01 : 1
            let group = CAAnimationGroup()
            group.animations = [alpha, scale]
            group.duration = duration
            group.isRemovedOnCompletion = true
            layer.add(group, forKey: "pop")
        }

        static func drop(_ icon: Icon, animated: Bool) {
            icon.cancel()
            let layer = icon.layer
            guard animated, layer.superlayer != nil, layer.contents != nil else {
                layer.contents = nil
                layer.removeFromSuperlayer()
                return
            }
            CATransaction.begin()
            CATransaction.setCompletionBlock {
                layer.contents = nil
                layer.removeFromSuperlayer()
            }
            Accessory.pop(layer, from: 1, to: 0, duration: 0.25)
            layer.opacity = 0
            CATransaction.commit()
        }

        func remove(animated: Bool = false) {
            text.contents = nil
            text.removeFromSuperlayer()
            for icon in icons { Accessory.drop(icon, animated: animated) }
            icons = []
        }
    }

    weak var images: LoomImageSource?
    private(set) var accessories: [Accessory?] = []
    private var iconNames: [[String]] = []
    private var textSizes: [CGSize] = []
    private let viewport = LoomLensLayers.plain()
    private let selection = LoomLensLayers.plain()
    private var labels: [CALayer] = []
    private var labelSizes: [CGSize] = []
    private var titles: [String] = []
    private var rendered: [(UInt64, CGColor, CGFloat)?] = []
    private var compact = false
    private var compactStyle: LoomCompactSegmentStyle?
    private var inactiveTextColor: CGColor?
    private var compactLabelImages: [(selected: CGImage?, inactive: CGImage?)] = []
    private var highlightedLabel: Int?
    private var overlapping = false
    private var overlappingOptions: Value = .null
    private var dark = false
    private var textColor: CGColor?
    private var choice = LoomSegmentSelection()
    private(set) var selectedIndex: Int? {
        get { choice.index }
        set { choice.index = newValue }
    }
    private var elementRightToLeft = false
    var accessibilityTabs: [String: LoomSegmentAccessibilityItem] = [:]
    private var selectionPosition: CGFloat?
    private var selectionSettlesAt: CFTimeInterval = 0
    private(set) var scrollOffset: CGFloat = 0
    private var lifted = false
    private var viewportWidth: CGFloat = -1
    private(set) lazy var lens = LoomSelectionLens(host: viewport, selection: selection)

    private struct Tracking {
        let start: CGPoint
        let pressedIndex: Int
        let startOffset: CGFloat
        let canScroll: Bool
        let slots: [CGRect]
        var position: CGFloat
        var moved = false
    }
    private var tracking: Tracking?
    weak var renderer: Renderer?
    private(set) var native: LoomGlassSegmentedControl?

    override func commonInit() {
        super.commonInit()
        masksToBounds = false
        selection.isHidden = true
        selection.masksToBounds = true
        selection.loomContinuousCorners = true
        selection.edgeAntialiasingMask = []
        viewport.addSublayer(selection)
        addSublayer(viewport)
    }

    var controlHeight: CGFloat {
        let natural = compactStyle?.height ?? (compact ? LoomSegmentsGeometry.compactHeight : LoomSegmentsGeometry.height)
        return bounds.height > 0 ? min(natural, bounds.height) : natural
    }
    var labelLayers: [CALayer] { labels }
    var selectionLayer: CALayer { selection }
    var isTracking: Bool { tracking != nil }

    private func dropNative() {
        guard let native else { return }
        native.unmount()
        renderer?.metalGlass.drop(control: self)
        self.native = nil
        viewport.isHidden = false
    }

    private func configureNative(_ e: Element, theme: LoomTheme) -> Bool {
        let s = e.style
        guard !s.glassSize.isEmpty, LoomMetalGlass.usable, let size = MetalGlassSegmentSize(name: s.glassSize) else {
            dropNative()
            return false
        }
        let titles = LoomSegmentOption.read(s.steps).map(\.title)
        let index = LoomSegmentSelection.nearestIndex(of: s.value, count: titles.count)
        let dark: Bool
        switch LoomSurfaceValues.field(s.backdrop, "appearance")?.text {
        case "dark": dark = true
        case "light": dark = false
        default: dark = theme.isDark
        }
        let key = LoomMetalGlass.stills ? LoomMetalGlass.stillKey : (renderer?.metalGlassKeyWindow ?? true)
        let control: LoomGlassSegmentedControl
        if let n = native {
            control = n
            control.configure(labels: titles, size: size, selected: index, dark: dark, key: key)
        } else {
            control = LoomGlassSegmentedControl(labels: titles, size: size, selected: index ?? 0)
            control.configure(labels: titles, size: size, selected: index, dark: dark, key: key)
            native = control
            tracking = nil
            lens.reset()
        }
        viewport.isHidden = true
        if index != nil { selectedIndex = index }
        control.mount(on: self)
        if let renderer {
            renderer.metalGlass.register(control: control, owner: self)
            LoomMetalGlass.track(renderer)
            control.redraw = { [weak renderer, weak control] in
                DispatchQueue.main.async { renderer?.drawMetalControl(control) }
            }
            renderer.scheduleMetalGlass()
        }
        let disabledOpacity = s.disabled ? Float(0.45 * s.opacity) : Float(s.opacity)
        if opacity != disabledOpacity { opacity = disabledOpacity }
        return true
    }

    func reset() {
        dropNative()
        tracking = nil
        lifted = false
        lens.reset()
        selection.removeAllAnimations()
        selection.isHidden = true
        choice = LoomSegmentSelection()
        overlappingOptions = .null
        accessibilityTabs = [:]
        selectionPosition = nil
        selectionSettlesAt = 0
        scrollOffset = 0
        viewportWidth = -1
        for (i, accessory) in accessories.enumerated() {
            guard let accessory else { continue }
            accessory.remove()
            if i < rendered.count { rendered[i] = nil }
        }
        accessories = Array(repeating: nil, count: labels.count)
        iconNames = []
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        let s = e.style
        if s.disabled { cancelTracking() }
        if configureNative(e, theme: theme) { return }
        let box = e.textLayout as? SegmentsBox
        let options = box == nil ? LoomSegmentOption.read(s.steps) : []
        let nextTitles = box?.key.titles ?? options.map(\.title)
        let optionIcons = box?.key.icons ?? options.map(\.icons)
        let nextIcons = optionIcons.contains { !$0.isEmpty } ? optionIcons : []
        let index = s.overlapping ? LoomSegmentSelection.exactIndex(of: s.value, count: nextTitles.count)
            : LoomSegmentSelection.nearestIndex(of: s.value, count: nextTitles.count)
        dark = LoomSurfaceValues.field(s.backdrop, "appearance")?.text == "dark"
        let tinted = LoomSegmentsGeometry.isTinted(s.backdrop)
        let color = dark || tinted ? LoomTheme.rgb(0xFFFFFF) : theme.color(.token("text"), default: "text")
        let tint = color.copy(alpha: tinted ? 0.15 : dark || theme.isDark ? 0.1 : 0.075) ?? color
        let nextCompactStyle = box?.key.compactStyle
        let nextInactiveTextColor = nextCompactStyle.map { theme.color($0.inactiveText, default: "secondary") }
        let compactChanged = compact != s.compact || compactStyle != nextCompactStyle || inactiveTextColor != nextInactiveTextColor
        let titlesChanged = titles != nextTitles
        let iconsChanged = iconNames != nextIcons
        let layoutChanged = overlapping != s.overlapping
        let nextOptions: Value = s.overlapping ? s.steps : .null
        let optionsChanged = nextOptions != overlappingOptions
        let selectionChangedDuringTracking = s.overlapping && index != selectedIndex && tracking != nil
        if optionsChanged || selectionChangedDuringTracking {
            overlappingOptions = nextOptions
            cancelTracking()
            lens.reset()
            choice.requestedID = nil
        } else if tracking != nil, nextTitles.count < titles.count {
            cancelTracking()
            choice.followedPosition = nil
        }
        compact = s.compact
        compactStyle = nextCompactStyle
        elementRightToLeft = e.rightToLeft
        inactiveTextColor = nextInactiveTextColor
        overlapping = s.overlapping
        lens.scale = contentsScale
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        selection.cornerRadius = max(0, (controlHeight - selectionInset * 2) / 2)
        let selectionColor = compactStyle.map { theme.color($0.selection, default: "surface") } ?? tint
        if selection.backgroundColor != selectionColor { selection.backgroundColor = selectionColor }
        if let compactStyle {
            backgroundColor = theme.color(compactStyle.track, default: "surface")
            cornerRadius = controlHeight / 2
        }
        if titlesChanged || iconsChanged || compactChanged || textColor != color || labels.count != (box?.boxes.count ?? labels.count) {
            titles = nextTitles
            textColor = color
            let parent = lens.contentLayer ?? viewport
            while labels.count > titles.count { labels.removeLast().removeFromSuperlayer() }
            while labels.count < titles.count {
                let l = LoomLensLayers.plain()
                l.contentsGravity = .center
                parent.addSublayer(l)
                labels.append(l)
            }
            rendered = Array(repeating: nil, count: labels.count)
            compactLabelImages = compactStyle == nil ? [] : Array(repeating: (nil, nil), count: labels.count)
            labelSizes = box?.sizes ?? Array(repeating: .zero, count: labels.count)
            textSizes = box?.boxes.map { $0.size } ?? Array(repeating: .zero, count: labels.count)
            iconNames = nextIcons
            syncAccessories(nextIcons, hasBox: box != nil)
        }
        if let box {
            for (i, l) in labels.enumerated() where i < box.boxes.count {
                let b = box.boxes[i]
                let target = (i < accessories.count ? accessories[i]?.text : nil) ?? l
                l.contentsScale = contentsScale
                target.contentsScale = contentsScale
                if let r = rendered[i], r.0 == b.serial, r.1 == color, r.2 == contentsScale { continue }
                rendered[i] = (b.serial, color, contentsScale)
                target.bounds = CGRect(origin: .zero, size: b.size)
                let selected = TextRasterizer.draw(b, color: color, size: b.size, scale: contentsScale, inset: Insets(), align: .start, space: rasterSpace)
                if let inactiveTextColor, compactLabelImages.indices.contains(i) {
                    let inactive = TextRasterizer.draw(b, color: inactiveTextColor, size: b.size, scale: contentsScale, inset: Insets(), align: .start, space: rasterSpace)
                    compactLabelImages[i] = (selected, inactive)
                    target.contents = i == highlightedLabel ? selected : inactive
                } else {
                    target.contents = selected
                }
            }
        }
        CATransaction.commit()
        if !iconNames.isEmpty {
            for accessory in accessories {
                for icon in accessory?.icons ?? [] where icon.scale != contentsScale { loadIcon(icon) }
            }
        }
        let disabledOpacity = s.disabled ? Float(0.45 * s.opacity) : Float(s.opacity)
        if opacity != disabledOpacity { opacity = disabledOpacity }
        let change: LoomSegmentSelection.Change = tracking != nil ? .keep
            : choice.update(to: index, position: s.position, shown: selectionPosition, count: titles.count,
                            overlapping: overlapping, contentChanged: optionsChanged || layoutChanged)
        switch change {
        case .keep:
            updateLayout(.immediate)
        case .clear:
            selectionPosition = nil
            updateLayout(.immediate)
        case let .move(target, animated):
            revealSelection(at: target)
            setSelection(position: target, animated: animated)
        }
    }

    private func syncAccessories(_ names: [[String]], hasBox: Bool) {
        while accessories.count > labels.count { accessories.removeLast()?.remove() }
        while accessories.count < labels.count { accessories.append(nil) }
        let animated = selectedIndex != nil
        for (i, label) in labels.enumerated() {
            let wanted = hasBox && i < names.count ? names[i] : []
            guard !wanted.isEmpty else {
                if let accessory = accessories[i] {
                    accessory.remove(animated: animated)
                    accessories[i] = nil
                }
                continue
            }
            let accessory: Accessory
            if let existing = accessories[i] {
                accessory = existing
            } else {
                accessory = Accessory()
                accessories[i] = accessory
                label.contents = nil
                label.addSublayer(accessory.text)
            }
            var unused = accessory.icons
            var next: [Accessory.Icon] = []
            for name in wanted {
                if let index = unused.firstIndex(where: { $0.name == name }) {
                    next.append(unused.remove(at: index))
                } else {
                    let icon = Accessory.Icon(name: name)
                    icon.animatesIn = animated
                    label.addSublayer(icon.layer)
                    next.append(icon)
                }
            }
            for icon in unused { Accessory.drop(icon, animated: animated) }
            accessory.icons = next
            for icon in next { loadIcon(icon) }
        }
    }

    private func loadIcon(_ icon: Accessory.Icon) {
        guard icon.scale != contentsScale else { return }
        icon.cancel()
        icon.scale = contentsScale
        icon.layer.contentsScale = contentsScale
        icon.layer.contents = nil
        guard let images, images.handles(icon.name) else { return }
        let generation = icon.generation
        let size = CGSize(width: LoomSegmentsGeometry.iconSize, height: LoomSegmentsGeometry.iconSize)
        icon.request = images.loadImage(icon.name, size: size, scale: contentsScale) { [weak icon] image, _ in
            guard let icon, icon.generation == generation else { return }
            LoomFrameCommit.perform { [weak icon] in
                guard let icon, icon.generation == generation else { return }
                let appears = icon.layer.contents == nil && image != nil && icon.animatesIn
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                icon.layer.contents = image
                CATransaction.commit()
                if appears { Accessory.pop(icon.layer, from: 0, to: 1, duration: 0.2) }
            }
        }
    }

    override func layoutContent() {
        if let native {
            native.dirty = true
            renderer?.scheduleMetalGlass()
            return
        }
        updateLayout(.immediate)
    }

    private var selectionInset: CGFloat { compactStyle?.selectionInset ?? LoomSegmentsGeometry.lensInset }
    private var slotInset: CGFloat { compactStyle == nil ? LoomSegmentsGeometry.lensInset : 0 }
    private var availableWidth: CGFloat { max(0, bounds.width - slotInset * 2) }
    private var springDuration: TimeInterval { compactStyle?.springDuration ?? 0.4 }
    private var rightToLeft: Bool { elementRightToLeft || compactStyle?.rightToLeft == true }

    private var slotWidths: [CGFloat] {
        if let compactStyle { return compactStyle.slotWidths(labelSizes) }
        let itemWidths = labelSizes.map { $0.width + LoomSegmentsGeometry.itemInset * 2 }
        return LoomSegmentsGeometry.slotWidths(itemWidths: itemWidths, availableWidth: availableWidth, paddingAllowance: LoomSegmentsGeometry.lensInset * 2) ?? itemWidths
    }

    var maximumScrollOffset: CGFloat { overlapping ? 0 : max(0, slotWidths.reduce(0, +) - availableWidth) }

    var slotFrames: [CGRect] {
        if overlapping {
            let frames = LoomSegmentsGeometry.overlappingFrames(labelWidths: labelSizes.map(\.width), height: controlHeight)
            return rightToLeft ? frames.map { CGRect(x: bounds.width - $0.maxX, y: $0.minY, width: $0.width, height: $0.height) } : frames
        }
        var x = slotInset - scrollOffset
        return slotWidths.map { width in
            let leading = rightToLeft ? bounds.width - x - width : x
            let slot = CGRect(x: leading, y: slotInset, width: width, height: controlHeight - slotInset * 2)
            x += width
            return slot
        }
    }

    private func revealSegment(at index: Int) {
        guard slotFrames.indices.contains(index) else { return }
        revealSelection(at: CGFloat(index))
    }

    private func revealSelection(at position: CGFloat) {
        guard !overlapping else { return }
        let slots = slotFrames
        guard !slots.isEmpty else { return }
        let slot = LoomSegmentsGeometry.selectionFrame(at: position, slots: slots)
        let leading = rightToLeft ? bounds.width - slot.maxX : slot.minX
        if leading < slotInset || slot.width > availableWidth {
            scrollOffset += leading - slotInset
        } else if leading + slot.width > bounds.width - slotInset {
            scrollOffset += leading + slot.width - bounds.width + slotInset
        }
    }

    func scrollSegments(to offset: CGFloat) {
        let offset = min(max(0, offset), maximumScrollOffset)
        guard scrollOffset != offset else { return }
        scrollOffset = offset
        updateLayout(.immediate)
    }

    private func setSelection(position: CGFloat, animated: Bool) {
        let shouldAnimate = animated && ((!overlapping && compactStyle == nil) || !LoomSelectionLens.reduceMotion())
        let transition: LoomSegmentsTransition
        if shouldAnimate {
            selectionSettlesAt = CACurrentMediaTime() + springDuration
            transition = .spring(springDuration)
        } else if compactStyle != nil, tracking?.moved == true, selectionSettlesAt > CACurrentMediaTime(), !LoomSelectionLens.reduceMotion() {
            transition = .easeOut(0.1)
        } else {
            transition = .immediate
            selection.removeAllAnimations()
        }
        selectionPosition = position
        updateCompactLabels(animated: shouldAnimate || tracking?.moved == true)
        updateLayout(transition)
    }

    private func updateCompactLabels(animated: Bool) {
        guard compactStyle != nil else { return }
        let index = selectionPosition.flatMap { Int(exactly: $0.rounded()) }
        guard highlightedLabel != index else { return }
        let previous = highlightedLabel
        highlightedLabel = index
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for target in [previous, index].compactMap({ $0 }) where compactLabelImages.indices.contains(target) {
            let label = labels[target]
            if animated, !LoomSelectionLens.reduceMotion() {
                let fade = TextLayer.contentTransition("fade")
                fade.duration = 0.15
                label.add(fade, forKey: kCATransition)
            }
            let images = compactLabelImages[target]
            label.contents = target == index ? images.selected : images.inactive
        }
        CATransaction.commit()
    }

    func updateLayout(_ transition: LoomSegmentsTransition) {
        let size = bounds.size
        if lens.updateMode(content: labels, permitsLens: compactStyle == nil) { lifted = false }
        let maximumOffset = maximumScrollOffset
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if viewportWidth != size.width, let selectedIndex { revealSegment(at: selectedIndex) }
        viewportWidth = size.width
        scrollOffset = min(max(0, scrollOffset), maximumOffset)
        viewport.frame = CGRect(origin: .zero, size: size)
        viewport.masksToBounds = maximumOffset > 0
        viewport.cornerRadius = maximumOffset > 0 ? size.height / 2 : 0
        let slots = slotFrames
        let labelScale = compactStyle == nil ? contentsScale : 1
        for (i, (l, slot)) in zip(labels, slots).enumerated() {
            let ls = i < labelSizes.count ? labelSizes[i] : l.bounds.size
            l.frame = CGRect(x: slot.minX + loomFloorPixels((slot.width - ls.width) / 2, scale: labelScale),
                             y: loomFloorPixels((size.height - ls.height) / 2, scale: labelScale), width: ls.width, height: ls.height)
            if i < accessories.count, let accessory = accessories[i], i < textSizes.count {
                let ts = textSizes[i]
                let mirrored = rightToLeft
                func place(_ x: CGFloat, _ width: CGFloat) -> CGFloat { mirrored ? ls.width - x - width : x }
                accessory.text.frame = CGRect(x: place(0, ts.width), y: loomFloorPixels((ls.height - ts.height) / 2, scale: contentsScale), width: ts.width, height: ts.height)
                let iconY = loomFloorPixels((ls.height - LoomSegmentsGeometry.iconSize) / 2, scale: contentsScale)
                for (k, icon) in accessory.icons.enumerated() {
                    let x = place(LoomSegmentsGeometry.iconX(textWidth: ts.width, index: k), LoomSegmentsGeometry.iconSize)
                    icon.layer.frame = CGRect(x: x, y: iconY, width: LoomSegmentsGeometry.iconSize, height: LoomSegmentsGeometry.iconSize)
                }
            }
        }
        var frame: CGRect?
        if let selectionPosition, !slots.isEmpty {
            let hitFrame = LoomSegmentsGeometry.selectionFrame(at: selectionPosition, slots: slots)
            let f = overlapping || compactStyle != nil ? hitFrame.insetBy(dx: selectionInset, dy: selectionInset) : hitFrame
            let t: LoomSegmentsTransition = selection.isHidden ? .immediate : transition
            selection.isHidden = false
            move(selection, to: f, transition: t)
            frame = f
        } else {
            selection.isHidden = true
            updateCompactLabels(animated: false)
        }
        CATransaction.commit()
        lens.update(selection: frame, lifted: lifted, sources: labels, transition: transition)
    }

    private func move(_ l: CALayer, to frame: CGRect, transition: LoomSegmentsTransition) {
        if compactStyle != nil, transition == .immediate, l.frame == frame, selectionSettlesAt > CACurrentMediaTime() {
            return
        }
        let from = l.presentation() ?? l
        let fromOrigin = l.animation(forKey: "position") != nil ? from.position : l.position
        let fromBounds = l.animation(forKey: "bounds") != nil || l.animation(forKey: "bounds.size.height") != nil ? from.bounds : l.bounds
        let toBounds = CGRect(origin: .zero, size: frame.size)
        let alreadyTargeted = l.position == frame.origin && l.bounds == toBounds
        l.position = frame.origin
        l.bounds = toBounds
        guard transition != .immediate else {
            if alreadyTargeted { return }
            l.removeAnimation(forKey: "position")
            l.removeAnimation(forKey: "bounds")
            l.removeAnimation(forKey: "bounds.size.height")
            return
        }
        func animation(_ key: String, from: Any, to: Any) -> CAAnimation {
            if case let .spring(duration) = transition {
                return SegmentsLayer.spring(key, from: from, to: to, duration: duration)
            }
            let move = CABasicAnimation(keyPath: key)
            if case let .easeOut(duration) = transition { move.duration = duration }
            move.timingFunction = CAMediaTimingFunction(name: .easeOut)
            move.fromValue = from
            move.toValue = to
            return move
        }
        if fromOrigin != frame.origin {
            l.add(animation("position", from: NSValue(point: fromOrigin), to: NSValue(point: frame.origin)), forKey: "position")
        }
        if fromBounds.size != frame.size {
            if fromBounds.width == frame.width {
                l.removeAnimation(forKey: "bounds")
                l.add(animation("bounds.size.height", from: NSNumber(value: Double(fromBounds.height)), to: NSNumber(value: Double(frame.height))), forKey: "bounds.size.height")
            } else {
                l.removeAnimation(forKey: "bounds.size.height")
                l.add(animation("bounds", from: NSValue(rect: CGRect(origin: .zero, size: fromBounds.size)), to: NSValue(rect: toBounds)), forKey: "bounds")
            }
        }
    }

    static func spring(_ keyPath: String, from: Any, to: Any, duration: TimeInterval) -> CASpringAnimation {
        let a = CASpringAnimation(keyPath: keyPath)
        a.mass = 3
        a.stiffness = 1000
        a.damping = 500
        a.initialVelocity = 0
        a.duration = 0.5
        a.timingFunction = CAMediaTimingFunction(name: .linear)
        a.fromValue = from
        a.toValue = to
        a.isRemovedOnCompletion = true
        a.fillMode = .forwards
        a.speed = Float(0.5 / duration)
        return a
    }

    func hover(at p: CGPoint?) {
        guard let native else { return }
        native.hover(at: p.map { native.localPoint($0, hostBounds: bounds) })
    }

    func press(at p: CGPoint) {
        if let native {
            native.press(at: native.localPoint(p, hostBounds: bounds))
            return
        }
        let slots = slotFrames
        guard !slots.isEmpty else { return }
        let pressedIndex: Int
        if compactStyle != nil {
            guard let hit = slots.firstIndex(where: { p.x >= $0.minX && p.x < $0.maxX }) else { return }
            pressedIndex = hit
        } else if overlapping, let nearest = LoomSegmentsGeometry.nearestSlot(to: p.x, frames: slots) {
            pressedIndex = nearest
        } else {
            let rtl = rightToLeft
            pressedIndex = slots.firstIndex(where: { rtl ? p.x >= $0.minX : p.x < $0.maxX }) ?? slots.count - 1
        }
        let canScroll = maximumScrollOffset > 0
        tracking = Tracking(start: p, pressedIndex: pressedIndex, startOffset: scrollOffset, canScroll: canScroll, slots: slots, position: CGFloat(pressedIndex))
        lens.updateMode(content: labels, permitsLens: compactStyle == nil)
        lifted = !canScroll && lens.liftsOnPress
        if !canScroll && (pressedIndex != selectedIndex || lifted) {
            setSelection(position: CGFloat(pressedIndex), animated: true)
        }
    }

    func drag(to p: CGPoint) {
        if let native {
            native.drag(to: native.localPoint(p, hostBounds: bounds))
            return
        }
        guard var t = tracking else { return }
        let outside = compactStyle != nil && !bounds.insetBy(dx: -24, dy: -24).contains(p)
        t.moved = t.moved || abs(p.x - t.start.x) > 2 || outside
        if outside, !t.canScroll {
            let previous = t.position
            if let selectedIndex { t.position = CGFloat(selectedIndex) }
            tracking = t
            if t.position != previous { setSelection(position: t.position, animated: true) }
            return
        }
        if t.moved && t.canScroll {
            tracking = t
            scrollSegments(to: t.startOffset + (t.start.x - p.x) * (rightToLeft ? -1 : 1))
        } else if t.moved {
            t.position = LoomSegmentsGeometry.position(forCenterX: t.slots[t.pressedIndex].midX + p.x - t.start.x, slots: t.slots)
            tracking = t
            setSelection(position: t.position, animated: false)
        } else {
            tracking = t
        }
    }

    func release(at p: CGPoint) -> (index: Int, changed: Bool)? {
        if let native {
            let before = selectedIndex
            guard let index = native.release(at: native.localPoint(p, hostBounds: bounds)) else { return nil }
            selectedIndex = index
            return (index, index != before)
        }
        guard let t = tracking else { return nil }
        tracking = nil
        if t.canScroll && t.moved { return nil }
        lifted = false
        guard let index = Int(exactly: t.position.rounded()), t.slots.indices.contains(index) else { return nil }
        let acceptsRelease = compactStyle != nil ? bounds.insetBy(dx: -24, dy: -24).contains(p) : overlapping || t.moved || bounds.contains(p)
        if acceptsRelease {
            let changed = index != selectedIndex
            if !overlapping { selectedIndex = index }
            revealSegment(at: index)
            setSelection(position: CGFloat(index), animated: true)
            return overlapping && t.moved && !changed ? nil : (index, changed)
        } else if let selectedIndex {
            setSelection(position: CGFloat(selectedIndex), animated: true)
        } else {
            updateLayout(.spring(springDuration))
        }
        return nil
    }

    func markAccessibilitySelection(_ id: String) {
        choice.requestedID = id
    }

    func isAccessibilitySelected(id: String, index: Int) -> Bool {
        choice.isSelected(id: id, at: index)
    }

    func cancelTracking() {
        if let native {
            if native.model.pressing { native.cancel() }
            return
        }
        guard tracking != nil else { return }
        tracking = nil
        lifted = false
        if let selectedIndex { setSelection(position: CGFloat(selectedIndex), animated: true) }
    }

    func scrollWheel(deltaX: CGFloat, deltaY: CGFloat, shift: Bool) -> Bool {
        let delta = shift && deltaX == 0 ? deltaY : deltaX
        guard maximumScrollOffset > 0, delta != 0, abs(delta) >= abs(deltaY) else { return false }
        scrollSegments(to: scrollOffset - delta * (rightToLeft ? -1 : 1))
        return true
    }
}
