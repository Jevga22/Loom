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

extension LoomSegmentsTransition {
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
    static let restingBlurRadius: CGFloat = 16

    static var reduceMotion: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    private(set) var layers: LoomLensLayers?
    var now: () -> CFTimeInterval = { CACurrentMediaTime() }
    var schedule: (TimeInterval, DispatchWorkItem) -> Void = { DispatchQueue.main.asyncAfter(deadline: .now() + $0, execute: $1) }
    private unowned let host: CALayer
    private unowned let selection: CALayer
    private var requestedMode: Bool?
    private var sources: [CALayer] = []
    private var plan = LoomSelectionLensPlan()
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
    var isLifted: Bool { plan.isLifted }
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
        plan.request(frame)
        self.sources = sources
        let opacity: Float = layers == nil ? 1 : 0
        if selection.opacity != opacity {
            selection.removeAnimation(forKey: "opacity")
            selection.opacity = opacity
        }
        guard layers != nil else { return }
        let lift = lifted && liftsOnPress
        run(LoomMetalGlass.usable ? plan.updateMetal(lifted: lift, now: now())
            : plan.update(lifted: lift, transition: transition, now: now()))
    }

    private func run(_ step: LoomSelectionLensPlan.Step) {
        if step.cancelsTravel { cancel(&travel) }
        if step.cancelsDrop { cancel(&drop) }
        if let next = step.render { render(selection: next.selection, lifted: next.lifted, animation: next.transition.lens) }
        guard let timer = step.timer else { return }
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            switch timer {
            case .travel: self.travel = nil
            case .drop: self.drop = nil
            }
            if let next = self.plan.fire(timer) { self.render(selection: next.selection, lifted: next.lifted, animation: next.transition.lens) }
        }
        switch timer {
        case .travel: travel = work
        case .drop: drop = work
        }
        schedule(step.delay, work)
    }

    private func cancel(_ work: inout DispatchWorkItem?) {
        work?.cancel()
        work = nil
    }

    func render(selection frame: CGRect?, lifted: Bool, animation: LoomLensAnimation) {
        guard let layers else { return }
        layers.layoutHost(host.bounds)
        guard let frame = plan.lensFrame(selection: frame, lifted: lifted) else {
            layers.reset()
            return
        }
        let sources = sources.map { l -> LoomLensSource in
            LoomLensSource(layer: l, frame: l.frame, bounds: l.bounds, magnificationCenter: CGPoint(x: l.frame.midX, y: l.frame.midY))
        }
        layers.update(lensFrame: frame, progress: lifted ? 1 : 0, backingScale: scale, animation: animation, restingBlurRadius: Self.restingBlurRadius, restingTint: selection.backgroundColor, sources: sources)
    }

    private func settle() {
        cancel(&travel)
        cancel(&drop)
        plan.settle()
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
    private var titles: [String] = []
    private var rendered: [(UInt64, CGColor, CGFloat)?] = []
    private var inactiveTextColor: CGColor?
    private var compactLabelImages: [(selected: CGImage?, inactive: CGImage?)] = []
    private var overlappingOptions: Value = .null
    private var dark = false
    private var textColor: CGColor?
    private var state = LoomSegmentsState()
    var accessibilityTabs: [String: LoomSegmentAccessibilityItem] = [:]
    private(set) lazy var lens = LoomSelectionLens(host: viewport, selection: selection)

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

    var selectedIndex: Int? { state.selectedIndex }
    var scrollOffset: CGFloat { state.scrollOffset }
    var controlHeight: CGFloat { current.layout.controlHeight }
    var maximumScrollOffset: CGFloat { current.layout.maximumScrollOffset }
    var slotFrames: [CGRect] { current.slots }
    var labelLayers: [CALayer] { labels }
    var selectionLayer: CALayer { selection }
    var isTracking: Bool { state.isTracking }
    private var compactStyle: LoomCompactSegmentStyle? { state.layout.compactStyle }

    private var current: LoomSegmentsState {
        var state = state
        state.layout.bounds = bounds
        return state
    }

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
            state.dropTracking()
            lens.reset()
        }
        viewport.isHidden = true
        if index != nil { state.selectedIndex = index }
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
        state.reset()
        lens.reset()
        selection.removeAllAnimations()
        selection.isHidden = true
        overlappingOptions = .null
        accessibilityTabs = [:]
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
        let allowsNoSelection = s.overlapping || s.value == -1
        let index = allowsNoSelection ? LoomSegmentSelection.exactIndex(of: s.value, count: nextTitles.count)
            : LoomSegmentSelection.nearestIndex(of: s.value, count: nextTitles.count)
        dark = LoomSurfaceValues.field(s.backdrop, "appearance")?.text == "dark"
        let tinted = LoomSegmentsGeometry.isTinted(s.backdrop)
        let color = dark || tinted ? LoomTheme.rgb(0xFFFFFF) : theme.color(.token("text"), default: "text")
        let tint = color.copy(alpha: tinted ? 0.15 : dark || theme.isDark ? 0.1 : 0.075) ?? color
        let nextCompactStyle = box?.key.compactStyle
        let nextInactiveTextColor = nextCompactStyle.map { theme.color($0.inactiveText, default: "secondary") }
        let compactChanged = state.layout.compact != s.compact || compactStyle != nextCompactStyle || inactiveTextColor != nextInactiveTextColor
        let titlesChanged = titles != nextTitles
        let iconsChanged = iconNames != nextIcons
        let layoutChanged = state.layout.overlapping != s.overlapping
        let nextOptions: Value = s.overlapping ? s.steps : .null
        let optionsChanged = nextOptions != overlappingOptions
        let selectionChangedDuringTracking = s.overlapping && index != selectedIndex && isTracking
        if optionsChanged || selectionChangedDuringTracking {
            overlappingOptions = nextOptions
            cancelTracking()
            lens.reset()
            state.request(nil)
        } else if isTracking, nextTitles.count < titles.count {
            cancelTracking()
            state.forgetAppliedPosition()
        }
        state.layout.bounds = bounds
        state.layout.compact = s.compact
        state.layout.compactStyle = nextCompactStyle
        state.layout.elementRightToLeft = e.rightToLeft
        inactiveTextColor = nextInactiveTextColor
        state.layout.overlapping = s.overlapping
        lens.scale = contentsScale
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        selection.cornerRadius = max(0, (controlHeight - state.layout.selectionInset * 2) / 2)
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
            state.layout.labelSizes = box?.sizes ?? Array(repeating: .zero, count: labels.count)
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
                    target.contents = i == state.highlighted ? selected : inactive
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
        perform(state.apply(index: index, position: s.position, count: titles.count, resets: s.overlapping && (optionsChanged || layoutChanged), clears: allowsNoSelection))
    }

    private func perform(_ change: LoomSegmentsState.Change) {
        switch change {
        case .none: return
        case let .layout(transition): updateLayout(transition)
        case let .selection(position, animated): setSelection(position: position, animated: animated)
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
            let (kept, unused) = LoomSegmentIcons.reuse(accessory.icons.map(\.name), for: wanted)
            let next = zip(wanted, kept).map { name, place -> Accessory.Icon in
                if let place { return accessory.icons[place] }
                let icon = Accessory.Icon(name: name)
                icon.animatesIn = animated
                label.addSublayer(icon.layer)
                return icon
            }
            for place in unused { Accessory.drop(accessory.icons[place], animated: animated) }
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

    func scrollSegments(to offset: CGFloat) {
        state.layout.bounds = bounds
        perform(state.scroll(to: offset))
    }

    private func setSelection(position: CGFloat, animated: Bool) {
        let movement = state.select(position, animated: animated, now: CACurrentMediaTime(), reduceMotion: LoomSelectionLens.reduceMotion())
        if movement.transition == .immediate { selection.removeAllAnimations() }
        updateCompactLabels(animated: movement.fadesLabels)
        updateLayout(movement.transition)
    }

    private func updateCompactLabels(animated: Bool) {
        guard let (previous, index) = state.highlight() else { return }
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
        if lens.updateMode(content: labels, permitsLens: compactStyle == nil) { state.lifted = false }
        state.layout.bounds = bounds
        let maximumOffset = state.fitViewport()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        viewport.frame = CGRect(origin: .zero, size: size)
        viewport.masksToBounds = maximumOffset > 0
        viewport.cornerRadius = maximumOffset > 0 ? size.height / 2 : 0
        let slots = state.slots
        let layout = state.layout
        for (i, (l, slot)) in zip(labels, slots).enumerated() {
            let ls = i < layout.labelSizes.count ? layout.labelSizes[i] : l.bounds.size
            l.frame = layout.labelFrame(size: ls, slot: slot, scale: contentsScale)
            if i < accessories.count, let accessory = accessories[i], i < textSizes.count {
                let ts = textSizes[i]
                accessory.text.frame = layout.textFrame(size: ts, label: ls, scale: contentsScale)
                for (k, icon) in accessory.icons.enumerated() {
                    icon.layer.frame = layout.iconFrame(at: k, textWidth: ts.width, label: ls, scale: contentsScale)
                }
            }
        }
        var frame: CGRect?
        if let position = state.position, !slots.isEmpty {
            let f = layout.pillFrame(at: position, slots: slots)
            let t: LoomSegmentsTransition = selection.isHidden ? .immediate : transition
            selection.isHidden = false
            move(selection, to: f, transition: t)
            frame = f
        } else {
            selection.isHidden = true
            updateCompactLabels(animated: false)
        }
        CATransaction.commit()
        lens.update(selection: frame, lifted: state.lifted, sources: labels, transition: transition)
    }

    private func move(_ l: CALayer, to frame: CGRect, transition: LoomSegmentsTransition) {
        if transition == .immediate, l.frame == frame, state.keepsSettling(now: CACurrentMediaTime()) {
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
        state.layout.bounds = bounds
        guard state.press(at: p) else { return }
        lens.updateMode(content: labels, permitsLens: compactStyle == nil)
        perform(state.lift(permitted: lens.liftsOnPress))
    }

    func drag(to p: CGPoint) {
        if let native {
            native.drag(to: native.localPoint(p, hostBounds: bounds))
            return
        }
        state.layout.bounds = bounds
        perform(state.drag(to: p))
    }

    func release(at p: CGPoint) -> (index: Int, changed: Bool)? {
        if let native {
            let before = selectedIndex
            guard let index = native.release(at: native.localPoint(p, hostBounds: bounds)) else { return nil }
            state.selectedIndex = index
            return (index, index != before)
        }
        state.layout.bounds = bounds
        let (pick, change) = state.release(at: p)
        perform(change)
        return pick.map { ($0.index, $0.changed) }
    }

    func markAccessibilitySelection(_ id: String) {
        state.request(id)
    }

    func isAccessibilitySelected(id: String, index: Int) -> Bool {
        state.isSelected(id: id, index: index)
    }

    func cancelTracking() {
        if let native {
            if native.model.pressing { native.cancel() }
            return
        }
        state.layout.bounds = bounds
        perform(state.cancel())
    }

    func scrollWheel(deltaX: CGFloat, deltaY: CGFloat, shift: Bool) -> Bool {
        state.layout.bounds = bounds
        guard let change = state.wheel(deltaX: deltaX, deltaY: deltaY, shift: shift) else { return false }
        perform(change)
        return true
    }
}
