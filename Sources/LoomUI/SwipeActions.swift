import AppKit
import LoomCore

public struct LoomRevealIcon {
    let layer: CALayer
    let size: CGSize
    let verticalOffset: CGFloat
    let setPlaying: (Bool) -> Void

    public init(layer: CALayer, size: CGSize, verticalOffset: CGFloat, setPlaying: @escaping (Bool) -> Void) {
        self.layer = layer
        self.size = size
        self.verticalOffset = verticalOffset
        self.setPlaying = setPlaying
    }
}

public typealias LoomRevealIconFactory = (_ action: String, _ color: CGColor, _ maxSide: CGFloat, _ displayScale: CGFloat) -> LoomRevealIcon?

final class LoomSwipeDragSession {
    weak var element: Element?
    let width: CGFloat
    var samples = LoomSwipeSamples()

    init(element: Element, width: CGFloat) {
        self.element = element
        self.width = width
    }
}

enum LoomRevealWheelGesture {
    case idle
    case waitingForDirection(began: NSEvent, point: CGPoint)
    case tracking(translation: CGFloat, skipsNextChange: Bool)
    case suppressingMomentum
}

struct LoomSwipeOption: Equatable {
    var id: String
    var title: String
    var icon: String
    var color: CGColor
    var iconColor: CGColor
    var textColor: CGColor
    var destructive: Bool
    var fill: Bool
    var closeOnUpdate: Bool
    var animationGroup: String?

    init(_ fields: LoomSwipeOptionFields, theme: LoomTheme) {
        id = fields.id
        title = fields.title
        icon = fields.icon
        color = theme.color(fields.color, default: "accent")
        iconColor = theme.color(fields.iconColor, default: "white")
        textColor = theme.color(fields.textColor, default: "secondary")
        destructive = fields.destructive
        fill = fields.fill
        closeOnUpdate = fields.closeOnUpdate
        animationGroup = fields.animationGroup
    }

    static func list(_ value: Value?, theme: LoomTheme) -> [LoomSwipeOption] {
        LoomSwipeOptionFields.list(value).map { LoomSwipeOption($0, theme: theme) }
    }

    var animationKey: String { animationGroup ?? id }
}

extension LoomSwipeOptionLists {
    func options(direction: CGFloat, rightToLeft: Bool, theme: LoomTheme) -> [LoomSwipeOption] {
        options(direction: direction, rightToLeft: rightToLeft).map { LoomSwipeOption($0, theme: theme) }
    }
}

final class LoomSwipeButton {
    let option: LoomSwipeOption
    let slot = CALayer()
    let background = CALayer()
    let highlight = CALayer()
    let iconClip = CALayer()
    let icon = CALayer()
    let title = CALayer()
    let image: CGImage?
    let animatedIcon: LoomRevealIcon?
    let titleSize: CGSize
    var displaysTitleInsidePill: Bool { image == nil && animatedIcon == nil }
    var highlighted = false
    private(set) var iconPlaying = false

    init(option: LoomSwipeOption, image: CGImage?, animatedIcon: LoomRevealIcon?, scale: CGFloat) {
        self.option = option
        self.image = image
        self.animatedIcon = animatedIcon
        let inside = image == nil && animatedIcon == nil
        let font = LoomFont.systemFont(ofSize: inside ? 13 : 11, weight: .medium)
        let (titleImage, size) = LoomSwipeButton.titleImage(option.title, font: font, color: inside ? option.iconColor : option.textColor, scale: scale)
        titleSize = size
        for l in [slot, background, highlight, iconClip, icon, title] {
            l.anchorPoint = .zero
            l.contentsScale = scale
            l.actions = LoomSwipeSession.noActions
            l.edgeAntialiasingMask = []
        }
        slot.anchorPoint = CGPoint(x: 0.5, y: 0.5)
        slot.allowsGroupOpacity = true
        background.backgroundColor = option.color
        highlight.backgroundColor = LoomSwipeButton.dimmed(option.color)
        highlight.opacity = 0
        iconClip.masksToBounds = true
        if #available(macOS 10.15, *) {
            background.cornerCurve = .continuous
            highlight.cornerCurve = .continuous
            iconClip.cornerCurve = .continuous
        }
        icon.contents = image
        icon.contentsGravity = .resizeAspect
        if let animatedIcon { icon.addSublayer(animatedIcon.layer) }
        title.contents = titleImage
        title.contentsGravity = .resize
        slot.addSublayer(background)
        slot.addSublayer(highlight)
        iconClip.addSublayer(icon)
        slot.addSublayer(iconClip)
        slot.addSublayer(title)
    }

    var placed: LoomSwipeLayout.Button {
        let icon = animatedIcon.map { LoomSwipeLayout.Icon(size: $0.size, offset: $0.verticalOffset, fits: false) }
            ?? image.map { LoomSwipeLayout.Icon(size: CGSize(width: CGFloat($0.width) / slot.contentsScale, height: CGFloat($0.height) / slot.contentsScale)) }
        return LoomSwipeLayout.Button(titleSize: titleSize, icon: icon)
    }

    func updateIcon(scale: Double, opacity: Double) {
        setIconPlaying(Self.iconShouldPlay(scale: scale, opacity: opacity, playing: iconPlaying))
    }

    static func iconShouldPlay(scale: Double, opacity: Double, playing: Bool) -> Bool {
        min(scale, opacity) >= 0.1 || playing && scale > 0.01
    }

    func setIconPlaying(_ playing: Bool) {
        guard let animatedIcon, iconPlaying != playing else { return }
        iconPlaying = playing
        animatedIcon.setPlaying(playing)
    }

    static func dimmed(_ c: CGColor) -> CGColor {
        let color = (NSColor(cgColor: c) ?? .black).usingColorSpace(.deviceRGB) ?? .black
        var h: CGFloat = 0, s: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        color.getHue(&h, saturation: &s, brightness: &b, alpha: &a)
        return NSColor(hue: h, saturation: s, brightness: max(0, min(1, b * 0.9)), alpha: a).cgColor
    }

    static func titleImage(_ text: String, font: LoomFont, color: CGColor, scale: CGFloat) -> (CGImage?, CGSize) {
        let scale = max(1, scale)
        let line = LoomCoreTextBackend.line(text, font: font, ink: color)
        var ascent: CGFloat = 0, descent: CGFloat = 0, leading: CGFloat = 0
        let width = CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, &leading))
        let pw = max(1, Int(ceil(width * scale))), ph = max(1, Int(ceil((ascent + descent) * scale)))
        let size = CGSize(width: CGFloat(pw) / scale, height: CGFloat(ph) / scale)
        guard let ctx = CGContext(data: nil, width: pw, height: ph, bitsPerComponent: 8, bytesPerRow: LoomBitmap.rowBytes(pw), space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) else { return (nil, size) }
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)
        ctx.setAllowsFontSmoothing(false)
        ctx.setShouldSmoothFonts(false)
        ctx.scaleBy(x: scale, y: scale)
        ctx.textPosition = CGPoint(x: 0, y: descent)
        CTLineDraw(line, ctx)
        return (ctx.makeImage(), size)
    }
}

final class LoomSwipeSession {
    static let noActions: [String: CAAction] = ["position": NSNull(), "bounds": NSNull(), "opacity": NSNull(), "sublayerTransform": NSNull(), "transform": NSNull(), "contents": NSNull(), "backgroundColor": NSNull(), "cornerRadius": NSNull(), "hidden": NSNull()]
    static let frameRate = 120.0
    static let continuationLead = 0.04

    weak var element: Element?
    weak var row: CALayer?
    let direction: CGFloat
    var optionLists: LoomSwipeOptionLists
    private(set) var options: [LoomSwipeOption]
    private(set) var buttons: [LoomSwipeButton]
    private(set) var layout: LoomSwipeLayout
    private let pills: Bool
    let container = CALayer()
    let containerFollowsRow: Bool
    let surfaceFollowsRow: Bool
    var surface: CALayer?
    var surfaceInset: CGFloat = 0
    let rowSize: CGSize
    let size: CGSize
    let scale: CGFloat
    var motion = LoomSwipeMotion()
    var time: CFTimeInterval
    var rest: (motion: LoomSwipeMotion, time: CFTimeInterval)?
    var generation = 0
    var tracking = false
    var lastTranslation: CGFloat = 0
    var samples = LoomSwipeSamples()
    var pressed: Int?
    var delivering = false
    var closingAfterOptionsUpdate = false
    var completion: (() -> Void)?
    var appliedOrigin: CGPoint = .zero
    weak var probeLayer: CALayer?
    var probeKey = ""
    var applied: [Comp?] = []
    var animated: [Bool] = []
    var targets: [Target] = []
    weak var view: LoomView?
    var timer: CFRunLoopTimer?
    var timerGeneration = 0
    var timerFire: CFTimeInterval = .infinity
    var idlePending = false
    var idleDeadline: CFTimeInterval = 0
    private struct NativePlacement {
        weak var view: NSView?
        var x: CGFloat
    }
    private var nativePlacements: [NativePlacement] = []
    private static let nativeAnimationKey = "loom.reveal.nativePosition"

    init(element: Element, row: CALayer, direction: CGFloat, optionLists: LoomSwipeOptionLists, options: [LoomSwipeOption], images: (String) -> CGImage?, animatedIcon: LoomRevealIconFactory?, pills: Bool, surface: (CGColor, CGFloat, CGFloat)?, scale: CGFloat, trailingInset: CGFloat) {
        self.element = element
        self.row = row
        containerFollowsRow = !row.masksToBounds
        surfaceFollowsRow = containerFollowsRow && !(row is FlatLayer) && row.contents == nil
        self.direction = direction
        self.optionLists = optionLists
        self.options = options
        self.pills = pills
        self.scale = max(1, scale)
        rowSize = row.bounds.size
        size = CGSize(width: max(0, rowSize.width - max(0, trailingInset)), height: rowSize.height)
        time = CACurrentMediaTime()
        (buttons, layout) = Self.makeButtons(options, direction: direction, size: size, scale: self.scale, pills: pills, images: images, animatedIcon: animatedIcon)
        container.anchorPoint = .zero
        container.masksToBounds = true
        container.edgeAntialiasingMask = []
        container.actions = LoomSwipeSession.noActions
        container.zPosition = 2
        if let (color, radius, inset) = surface {
            let l = CALayer()
            l.actions = LoomSwipeSession.noActions
            l.anchorPoint = .zero
            l.zPosition = surfaceFollowsRow ? -2 : 0
            if #available(macOS 10.15, *) { l.cornerCurve = .continuous }
            l.backgroundColor = color
            l.cornerRadius = radius
            l.opacity = 0
            surfaceInset = inset
            self.surface = l
        }
        installButtons()
    }

    private static func makeButtons(_ options: [LoomSwipeOption], direction: CGFloat, size: CGSize, scale: CGFloat, pills: Bool, images: (String) -> CGImage?, animatedIcon: LoomRevealIconFactory?) -> ([LoomSwipeButton], LoomSwipeLayout) {
        let titleFont = LoomFont.systemFont(ofSize: 11, weight: .medium)
        let titleLineHeight = ceil(titleFont.ascender - titleFont.descender + titleFont.leading)
        let iconMaxSide = LoomSwipeMetrics.metrics(for: size.height, hasVisualIcons: true, scale: 0.8, titleLineHeight: titleLineHeight).iconMaxSide
        let buttons = options.map { option in
            LoomSwipeButton(option: option, image: option.icon.isEmpty ? nil : images(option.icon),
                            animatedIcon: animatedIcon?(option.id, option.color, iconMaxSide, scale), scale: scale)
        }
        let placed = buttons.map(\.placed)
        let metrics = LoomSwipeMetrics.fitting(height: size.height, buttons: placed, pills: pills, titleLineHeight: titleLineHeight)
        return (buttons, LoomSwipeLayout(metrics: metrics, buttons: placed, direction: direction, size: size, scale: scale))
    }

    private func installButtons() {
        let order = direction > 0 ? Array(buttons.reversed()) : buttons
        for button in order { container.addSublayer(button.slot) }
        motion.configure(layout.parameters(isDestructive: primary?.destructive ?? false))
    }

    func matchesOptionStructure(_ updated: [LoomSwipeOption]) -> Bool {
        options.map(\.animationKey) == updated.map(\.animationKey) && options.map(\.destructive) == updated.map(\.destructive)
    }

    func replaceOptions(_ updated: [LoomSwipeOption], images: (String) -> CGImage?, animatedIcon: LoomRevealIconFactory?, animated shouldAnimate: Bool) {
        dropAnimations()
        for button in buttons {
            button.setIconPlaying(false)
            button.slot.removeFromSuperlayer()
        }
        pressed = nil
        targets.removeAll()
        applied.removeAll()
        animated.removeAll()
        options = updated
        (buttons, layout) = Self.makeButtons(updated, direction: direction, size: size, scale: scale, pills: pills, images: images, animatedIcon: animatedIcon)
        installButtons()
        if motion.state == .open || motion.state == .settling(open: true) {
            motion.settle(to: motion.parameters.openDistance, velocity: motion.body.velocity, animated: shouldAnimate)
        }
        applyCurrent()
    }

    var primary: LoomSwipeOption? { direction > 0 ? options.first : options.last }

    func catchUp(to now: CFTimeInterval) {
        var t = time
        if let r = rest, now >= r.time {
            motion = r.motion
            t = r.time
        }
        let step = 1 / LoomSwipeSession.frameRate
        while now - t > 0.000001, !motion.isAtRest {
            let dt = min(step, now - t)
            motion.advance(by: dt)
            t += dt
        }
        time = now
        rest = nil
    }

    func header(_ m: LoomSwipeMotion) -> LoomSwipeLayout.Header { layout.header(m) }

    func buttonFrame(_ m: LoomSwipeMotion, _ index: Int, distance: CGFloat) -> LoomSwipeButtonFrame { layout.buttonFrame(m, index, distance: distance) }

    func frame(_ m: LoomSwipeMotion) -> LoomSwipeFrame { layout.frame(m) }

    enum Kind { case point, size, number, translation, scale }

    struct Comp: Equatable {
        var kind: Kind
        var a: CGFloat
        var b: CGFloat = 0
        var c: CGFloat = 0

        var object: NSObject {
            switch kind {
            case .point: return NSValue(point: CGPoint(x: a, y: b))
            case .size: return NSValue(rect: CGRect(x: 0, y: 0, width: a, height: b))
            case .number: return NSNumber(value: Float(a))
            case .translation: return NSValue(caTransform3D: CATransform3DMakeTranslation(a, 0, 0))
            case .scale: return NSNumber(value: Double(a))
            }
        }
    }

    func emit(_ f: LoomSwipeFrame, rowOrigin: CGPoint, _ put: (CALayer, String, Comp) -> Void) {
        emit(offset: f.offset, strip: f.strip, surfaceOpacity: f.surfaceOpacity, rowOrigin: rowOrigin, button: { f.buttons[$0] }, put)
    }

    func emit(_ m: LoomSwipeMotion, rowOrigin: CGPoint, _ put: (CALayer, String, Comp) -> Void) {
        let h = header(m)
        emit(offset: h.offset, strip: h.strip, surfaceOpacity: h.surfaceOpacity, rowOrigin: rowOrigin, button: { buttonFrame(m, $0, distance: h.distance) }, put)
    }

    func emit(offset: CGFloat, strip: CGRect, surfaceOpacity: CGFloat, rowOrigin: CGPoint, button: (Int) -> LoomSwipeButtonFrame, _ put: (CALayer, String, Comp) -> Void) {
        if let row = row { put(row, "transform", Comp(kind: .translation, a: offset)) }
        let stripOrigin = containerFollowsRow
            ? CGPoint(x: strip.minX - offset, y: strip.minY)
            : CGPoint(x: rowOrigin.x + strip.minX, y: rowOrigin.y + strip.minY)
        put(container, "position", Comp(kind: .point, a: stripOrigin.x, b: stripOrigin.y))
        put(container, "bounds", Comp(kind: .size, a: strip.width, b: strip.height))
        if let s = surface {
            put(s, "opacity", Comp(kind: .number, a: surfaceOpacity))
            if !surfaceFollowsRow { put(s, "transform", Comp(kind: .translation, a: offset)) }
        }
        for i in buttons.indices {
            let b = buttons[i], g = button(i)
            put(b.slot, "position", Comp(kind: .point, a: g.slot.midX, b: g.slot.midY))
            put(b.slot, "bounds", Comp(kind: .size, a: g.slot.width, b: g.slot.height))
            put(b.slot, "opacity", Comp(kind: .number, a: g.opacity))
            put(b.slot, "sublayerTransform.scale", Comp(kind: .scale, a: g.scale >= 0.999 ? 1 : g.scale))
            put(b.background, "position", Comp(kind: .point, a: g.background.minX, b: g.background.minY))
            put(b.background, "bounds", Comp(kind: .size, a: g.background.width, b: g.background.height))
            put(b.background, "cornerRadius", Comp(kind: .number, a: g.radius))
            put(b.icon, "position", Comp(kind: .point, a: g.icon.minX, b: g.icon.minY))
            put(b.icon, "bounds", Comp(kind: .size, a: g.icon.width, b: g.icon.height))
            put(b.title, "position", Comp(kind: .point, a: g.title.minX, b: g.title.minY))
            put(b.title, "bounds", Comp(kind: .size, a: g.title.width, b: g.title.height))
            put(b.title, "opacity", Comp(kind: .number, a: g.titleOpacity))
        }
    }

    var rowOrigin: CGPoint {
        guard let row = row else { return .zero }
        return CGPoint(x: row.position.x - row.anchorPoint.x * row.bounds.width, y: row.position.y - row.anchorPoint.y * row.bounds.height)
    }

    func attach() {
        guard let row = row, let parent = row.superlayer else { return }
        if containerFollowsRow {
            if container.superlayer !== row { row.addSublayer(container) }
        } else if container.superlayer !== parent {
            parent.insertSublayer(container, above: row)
        }
        if let s = surface {
            if surfaceFollowsRow {
                if s.superlayer !== row { row.insertSublayer(s, at: 0) }
            } else if s.superlayer !== parent {
                parent.insertSublayer(s, below: row)
            }
            let origin: CGPoint = surfaceFollowsRow ? .zero : rowOrigin
            s.bounds = CGRect(x: 0, y: 0, width: max(0, size.width - 2 * surfaceInset), height: max(0, size.height - 2 * surfaceInset))
            s.position = CGPoint(x: origin.x + surfaceInset, y: origin.y + surfaceInset)
        }
    }

    func detach() {
        for button in buttons { button.setIconPlaying(false) }
        container.removeFromSuperlayer()
        surface?.removeFromSuperlayer()
        placeNativeViews(offset: 0)
        nativePlacements.removeAll()
        if let row = row {
            row.removeAnimation(forKey: "loom.reveal.transform")
            row.transform = CATransform3DIdentity
        }
    }

    func syncNativeViews(_ views: [NSView]) -> Bool {
        let changed = nativePlacements.count != views.count || zip(nativePlacements, views).contains { $0.view !== $1 }
        if changed {
            for placement in nativePlacements where !views.contains(where: { $0 === placement.view }) {
                placement.view?.layer?.removeAnimation(forKey: Self.nativeAnimationKey)
            }
        }
        let offset = row?.transform.m41 ?? 0
        nativePlacements = views.map { NativePlacement(view: $0, x: $0.frame.minX - offset) }
        return changed
    }

    private func placeNativeViews(offset: CGFloat, animation: CAKeyframeAnimation? = nil) {
        for placement in nativePlacements {
            guard let view = placement.view, view.superview != nil else { continue }
            let origin = CGPoint(x: placement.x + offset, y: view.frame.minY)
            if view.frame.origin != origin { view.setFrameOrigin(origin) }
            if let animation, let layer = view.layer {
                layer.add(animation, forKey: Self.nativeAnimationKey)
            } else {
                view.layer?.removeAnimation(forKey: Self.nativeAnimationKey)
            }
        }
    }

    static func tolerance(_ kind: Kind) -> CGFloat {
        switch kind {
        case .point, .size, .translation: return 0.02
        case .number: return 0.001
        case .scale: return 0.0001
        }
    }

    struct Track {
        var tolerance: CGFloat = 0
        var count = 0
        var anchor = 0
        var constant = true
        var scalar = true
        var first = Comp(kind: .number, a: 0)
        var a = Comp(kind: .number, a: 0)
        var last = Comp(kind: .number, a: 0)
        var lo = Comp(kind: .number, a: -.infinity, b: -.infinity, c: -.infinity)
        var hi = Comp(kind: .number, a: .infinity, b: .infinity, c: .infinity)
        var kept: [(Int, Comp)] = []

        mutating func reset() {
            lo.a = -.infinity; lo.b = -.infinity; lo.c = -.infinity
            hi.a = .infinity; hi.b = .infinity; hi.c = .infinity
        }

        mutating func feed(_ v: Comp) {
            let j = count
            count += 1
            if j == 0 {
                tolerance = LoomSwipeSession.tolerance(v.kind)
                first = v
                a = v
                last = v
                return
            }
            if constant {
                if v == first {
                    last = v
                    return
                }
                constant = false
            }
            if scalar && (v.b != first.b || v.c != first.c) { scalar = false }
            let k = j - 1
            if k > anchor {
                let d = CGFloat(k - anchor), t = tolerance
                lo.a = max(lo.a, (last.a - t - a.a) / d); hi.a = min(hi.a, (last.a + t - a.a) / d)
                lo.b = max(lo.b, (last.b - t - a.b) / d); hi.b = min(hi.b, (last.b + t - a.b) / d)
                lo.c = max(lo.c, (last.c - t - a.c) / d); hi.c = min(hi.c, (last.c + t - a.c) / d)
            }
            let d = CGFloat(j - anchor)
            let sa = (v.a - a.a) / d, sb = (v.b - a.b) / d, sc = (v.c - a.c) / d
            if !(sa >= lo.a && sa <= hi.a && sb >= lo.b && sb <= hi.b && sc >= lo.c && sc <= hi.c) {
                anchor = k
                a = last
                kept.append((k, last))
                reset()
            }
            last = v
        }

        var animates: Bool { !constant && count > 1 }

        func keyPath(_ key: String) -> String {
            guard scalar else { return key }
            switch first.kind {
            case .point: return key + ".x"
            case .size: return "bounds.size.width"
            case .translation: return "transform.translation.x"
            case .number, .scale: return key
            }
        }

        func value(_ c: Comp) -> NSObject {
            scalar && c.kind != .number ? NSNumber(value: Double(c.a)) : c.object
        }

        func values(relativeTo origin: CGFloat? = nil) -> NSArray {
            func valueForTrack(_ component: Comp) -> NSObject {
                if let origin { return NSNumber(value: Double(component.a - origin)) }
                return value(component)
            }
            let values = NSMutableArray(capacity: kept.count + 2)
            values.add(valueForTrack(first))
            for (_, c) in kept { values.add(valueForTrack(c)) }
            values.add(valueForTrack(last))
            return values
        }

        func times(duration: Int, cache: inout [[Int]: NSArray]) -> NSArray {
            var indices = [Int]()
            indices.reserveCapacity(kept.count + 1)
            for (i, _) in kept { indices.append(i) }
            indices.append(count - 1)
            if let t = cache[indices] { return t }
            let n = Double(max(1, duration))
            let times = NSMutableArray(capacity: indices.count + 1)
            times.add(NSNumber(value: 0.0))
            for i in indices { times.add(NSNumber(value: Double(i) / n)) }
            cache[indices] = times
            return times
        }
    }

    struct Target {
        let layer: CALayer
        let aliases: [CALayer]
        let key: String
        let animationKey: String

        func set(_ c: Comp) {
            Target.set(layer, key, c)
            for l in aliases { Target.set(l, key, c) }
        }

        static func set(_ l: CALayer, _ key: String, _ c: Comp) {
            switch c.kind {
            case .point: l.position = CGPoint(x: c.a, y: c.b)
            case .size: l.bounds = CGRect(x: 0, y: 0, width: c.a, height: c.b)
            case .translation: l.transform = CATransform3DMakeTranslation(c.a, 0, 0)
            case .scale: l.setValue(c.object, forKeyPath: key)
            case .number:
                if key == "opacity" { l.opacity = Float(c.a) } else if key == "cornerRadius" { l.cornerRadius = c.a } else { l.setValue(c.object, forKeyPath: key) }
            }
        }

        func add(_ a: CAAnimation) {
            layer.add(a, forKey: animationKey)
            for l in aliases { l.add(a, forKey: animationKey) }
        }

        func remove() {
            layer.removeAnimation(forKey: animationKey)
            for l in aliases { l.removeAnimation(forKey: animationKey) }
        }
    }

    struct Simulation {
        var motion: LoomSwipeMotion
        var steps: Int
        var tracks: ContiguousArray<Track>
        var iconChanges: [IconChange]
    }

    struct IconChange {
        let step: Int
        let index: Int
        let playing: Bool
    }

    func simulate(_ initial: LoomSwipeMotion, origin: CGPoint, horizon: Int) -> Simulation {
        var m = initial
        var tracks: ContiguousArray<Track> = []
        tracks.reserveCapacity(targets.count)
        var steps = 0
        emit(m, rowOrigin: origin) { _, _, value in
            var t = Track()
            t.feed(value)
            tracks.append(t)
        }
        let step = 1 / LoomSwipeSession.frameRate
        let count = tracks.count
        let animatedIcons = buttons.indices.filter { buttons[$0].animatedIcon != nil }
        var playing = buttons.map(\.iconPlaying)
        var iconChanges: [IconChange] = []

        func advance(_ didAdvance: (LoomSwipeMotion) -> Void) {
            while !m.isAtRest && steps < horizon {
                m.advance(by: step)
                steps += 1
                didAdvance(m)
                for index in animatedIcons {
                    let order = direction > 0 ? index : buttons.count - 1 - index
                    let next = LoomSwipeButton.iconShouldPlay(scale: m.scales[order].value, opacity: m.opacities[order].value, playing: playing[index])
                    if next != playing[index] {
                        playing[index] = next
                        iconChanges.append(IconChange(step: steps, index: index, playing: next))
                    }
                }
            }
        }

        if #available(macOS 10.14.4, *) {
            var buffer = tracks.mutableSpan
            advance { motion in
                var i = 0
                emit(motion, rowOrigin: origin) { _, _, value in
                    if i < count { buffer[i].feed(value) }
                    i += 1
                }
            }
        } else {
            advance { motion in
                var i = 0
                emit(motion, rowOrigin: origin) { _, _, value in
                    if i < count { tracks[i].feed(value) }
                    i += 1
                }
            }
        }
        return Simulation(motion: m, steps: steps, tracks: tracks, iconChanges: iconChanges)
    }

    func render(now: CFTimeInterval) {
        updateIcons(motion)
        generation += 1
        rest = nil
        idlePending = false
        if motion.isAtRest {
            renderNow(now)
            return
        }
        if motion.state == .dragging {
            applyCurrent()
            awaitIdle(now)
            return
        }
        let generation = self.generation
        CFRunLoopPerformBlock(CFRunLoopGetMain(), CFRunLoopMode.commonModes.rawValue) { [weak self] in
            guard let self = self, self.generation == generation else { return }
            self.renderNow(now)
        }
        CFRunLoopWakeUp(CFRunLoopGetMain())
    }

    private func updateIcons(_ motion: LoomSwipeMotion) {
        for i in buttons.indices where buttons[i].animatedIcon != nil {
            let order = direction > 0 ? i : buttons.count - 1 - i
            buttons[i].updateIcon(scale: motion.scales[order].value, opacity: motion.opacities[order].value)
        }
    }

    func settled(_ remaining: Double) {
        idlePending = false
        guard remaining > 0 else {
            guard let view = view else { return }
            catchUp(to: max(CACurrentMediaTime(), time))
            view.restReveal(self)
            return
        }
        timerGeneration = generation
        arm(in: remaining)
    }

    func awaitIdle(_ now: CFTimeInterval) {
        let interval = samples.lastInterval ?? 1 / 60.0
        idleDeadline = now + min(1 / 30, max(1.5 / LoomSwipeSession.frameRate, 1.5 * interval))
        idlePending = true
        let current = CACurrentMediaTime()
        if timerFire > current, timerFire <= idleDeadline { return }
        arm(in: max(0, idleDeadline - current))
    }

    func arm(in remaining: Double) {
        timerFire = CACurrentMediaTime() + remaining
        let fire = CFAbsoluteTimeGetCurrent() + remaining
        if let t = timer {
            CFRunLoopTimerSetNextFireDate(t, fire)
            return
        }
        let t = CFRunLoopTimerCreateWithHandler(nil, fire, 1_000_000, 0, 0) { [weak self] _ in self?.timerFired() }
        CFRunLoopAddTimer(CFRunLoopGetMain(), t, .commonModes)
        timer = t
    }

    func timerFired() {
        timer.map { CFRunLoopTimerSetNextFireDate($0, CFAbsoluteTimeGetCurrent() + 1_000_000) }
        timerFire = .infinity
        if idlePending {
            guard motion.state == .dragging, let view = view, view.isLiveReveal(self) else {
                idlePending = false
                return
            }
            let remaining = idleDeadline - CACurrentMediaTime()
            if remaining > 0.0005 {
                arm(in: remaining)
                return
            }
            idlePending = false
            renderNow(time)
            return
        }
        guard timerGeneration == generation, let view = view, view.isLiveReveal(self) else { return }
        catchUp(to: max(CACurrentMediaTime(), time))
        view.restReveal(self)
    }

    func invalidateTimer() {
        if let t = timer { CFRunLoopTimerInvalidate(t) }
        timer = nil
        timerFire = .infinity
        idlePending = false
    }

    deinit {
        invalidateTimer()
    }

    func applyCurrent() {
        guard row != nil else { return }
        attach()
        let origin = rowOrigin
        appliedOrigin = origin
        prepareTargets(origin)
        var i = 0
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        emit(motion, rowOrigin: origin) { _, _, value in
            if i < targets.count {
                if animated[i] {
                    targets[i].remove()
                    animated[i] = false
                    targets[i].set(value)
                    applied[i] = value
                } else if applied[i] != value || i == 0 && targets[i].layer.transform.m41 != value.a {
                    targets[i].set(value)
                    applied[i] = value
                }
            }
            i += 1
        }
        placeNativeViews(offset: header(motion).offset)
        CATransaction.commit()
        probeLayer = nil
    }

    func prepareTargets(_ origin: CGPoint) {
        guard targets.isEmpty else { return }
        do {
            let shared = Dictionary(uniqueKeysWithValues: buttons.map { (ObjectIdentifier($0.background), [$0.highlight, $0.iconClip]) })
            emit(motion, rowOrigin: origin) { layer, key, _ in targets.append(Target(layer: layer, aliases: shared[ObjectIdentifier(layer)] ?? [], key: key, animationKey: "loom.reveal." + key)) }
            applied = Array(repeating: nil, count: targets.count)
            animated = Array(repeating: false, count: targets.count)
        }
    }

    func dropAnimations() {
        guard animated.contains(true) else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for i in animated.indices where animated[i] {
            targets[i].remove()
            animated[i] = false
        }
        placeNativeViews(offset: header(motion).offset)
        CATransaction.commit()
        probeLayer = nil
    }

    func renderNow(_ now: CFTimeInterval) {
        guard row != nil else { return }
        attach()
        let origin = rowOrigin
        appliedOrigin = origin
        prepareTargets(origin)
        let sim = simulate(motion, origin: origin, horizon: 600)
        let generation = self.generation
        for change in sim.iconChanges {
            let delay = now + Double(change.step) / Self.frameRate - CACurrentMediaTime()
            if delay <= 0 {
                buttons[change.index].setIconPlaying(change.playing)
            } else {
                DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
                    guard let self, self.generation == generation else { return }
                    self.buttons[change.index].setIconPlaying(change.playing)
                }
            }
        }
        let duration = Double(sim.steps) / LoomSwipeSession.frameRate
        rest = (sim.motion, now + duration)
        probeLayer = nil
        let start = sim.steps > 0 ? container.convertTime(now, from: nil) : 0
        var timesCache: [[Int]: NSArray] = [:]
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for i in 0..<min(sim.tracks.count, targets.count) {
            let t = targets[i]
            let track = sim.tracks[i]
            let final = track.last
            if track.animates {
                if applied[i] != final || i == 0 && t.layer.transform.m41 != final.a { t.set(final) }
                applied[i] = final
                animated[i] = true
                let a = CAKeyframeAnimation(keyPath: track.keyPath(t.key))
                a.setValue(track.values(), forKey: "values")
                a.setValue(track.times(duration: sim.steps, cache: &timesCache), forKey: "keyTimes")
                a.duration = duration
                a.beginTime = start
                a.calculationMode = .linear
                t.add(a)
                if probeLayer == nil {
                    probeLayer = t.layer
                    probeKey = t.animationKey
                }
            } else {
                let wasAnimated = animated[i]
                if wasAnimated {
                    t.remove()
                    animated[i] = false
                }
                if wasAnimated || applied[i] != final || i == 0 && t.layer.transform.m41 != final.a {
                    t.set(final)
                    applied[i] = final
                }
            }
        }
        if !nativePlacements.isEmpty, let translation = sim.tracks.first {
            let offset = translation.last.a
            let animation: CAKeyframeAnimation?
            if translation.animates {
                let motion = CAKeyframeAnimation(keyPath: "position.x")
                motion.setValue(translation.values(relativeTo: offset), forKey: "values")
                motion.setValue(translation.times(duration: sim.steps, cache: &timesCache), forKey: "keyTimes")
                motion.isAdditive = true
                motion.duration = duration
                motion.beginTime = start
                motion.calculationMode = .linear
                animation = motion
            } else {
                animation = nil
            }
            placeNativeViews(offset: offset, animation: animation)
        }
        CATransaction.commit()
        if sim.steps == 0 {
            settled(0)
            return
        }
        settled(max(0, now + duration - (sim.motion.isAtRest ? 0 : LoomSwipeSession.continuationLead) - CACurrentMediaTime()))
    }
}

extension LoomView {
    func revealElement(at p: CGPoint) -> Element? {
        hit(runtime.root, p, { element in
            guard !element.style.disabled, element.style.onReveal != nil, case let .record(options) = element.style.reveal,
                  LoomSwipeOptionLists.isOffered(options), revealEdgeClaims(element, options, at: p) else { return false }
            return !LoomSwipeOptionLists.drags(options) || !overflowingStrip(at: p)
        })?.0
    }

    func overflowingStrip(at p: CGPoint) -> Bool {
        deepestElement(at: p) { $0.kind == .hscroll && !$0.style.pager && $0.contentSize.width > $0.frame.width + 1 } != nil
    }

    static func isSwipeDrag(_ e: Element) -> Bool {
        guard case let .record(options) = e.style.reveal else { return false }
        return LoomSwipeOptionLists.drags(options)
    }

    private func beginSwipeDrag(_ e: Element, direction: CGFloat) -> Bool {
        guard case let .record(options) = e.style.reveal, !e.style.disabled, e.style.onReveal != nil,
              LoomSwipeOptionLists.allowsDrag(options, direction: direction, rightToLeft: e.rightToLeft) else { return false }
        if let s = revealSession {
            revealSession = nil
            closeOther(s, CACurrentMediaTime())
        }
        if swipeDrag != nil { finishSwipeDrag(cancelled: true) }
        let session = LoomSwipeDragSession(element: e, width: rect(of: e).width)
        swipeDrag = session
        session.samples.add(0, at: revealSampleClock())
        emitSwipeDrag(session, phase: "began", translation: 0, velocity: 0)
        return true
    }

    private func updateSwipeDrag(_ s: LoomSwipeDragSession, translation: CGFloat, velocity: CGFloat?) {
        let now = revealSampleClock()
        s.samples.add(translation, at: now)
        emitSwipeDrag(s, phase: "changed", translation: translation, velocity: velocity ?? s.samples.velocity(at: now))
    }

    func finishSwipeDrag(translation: CGFloat? = nil, velocity: CGFloat? = nil, cancelled: Bool) {
        guard let s = swipeDrag else { return }
        swipeDrag = nil
        let now = revealSampleClock()
        let v = velocity ?? s.samples.velocity(at: now)
        emitSwipeDrag(s, phase: cancelled ? "cancelled" : "ended", translation: translation ?? s.samples.translation, velocity: v)
    }

    private func emitSwipeDrag(_ s: LoomSwipeDragSession, phase: String, translation: CGFloat, velocity: CGFloat) {
        guard let e = s.element, let action = e.style.onReveal else { return }
        let report = LoomSwipeSamples.report(phase: phase, translation: translation, velocity: velocity, width: s.width, rightToLeft: e.rightToLeft)
        runtime.perform(action: action, on: e, arguments: [report])
    }

    func revealEdgeClaims(_ row: Element, _ options: LoomRecord, at p: CGPoint) -> Bool {
        LoomSwipeOptionLists.edgeClaims(options) {
            let frame = rect(of: row)
            return (p.x - frame.minX, frame.width)
        }
    }

    func revealEdgeBlocksPaging(_ row: Element, at p: CGPoint) -> Bool {
        guard case let .record(options) = row.style.reveal else { return false }
        return revealEdgeClaims(row, options, at: p)
    }

    public var isRevealActive: Bool { revealSession != nil }

    public var isRevealOpen: Bool { revealSession?.motion.wantsOpen ?? false }

    public var isTrackingReveal: Bool { revealSession?.tracking == true }

    @discardableResult public func beginReveal(at p: CGPoint, direction: CGFloat) -> Bool {
        guard let e = revealElement(at: p) else { return false }
        return beginReveal(e, direction: direction)
    }

    @discardableResult func beginReveal(_ e: Element, direction: CGFloat) -> Bool {
        if LoomView.isSwipeDrag(e) { return beginSwipeDrag(e, direction: direction) }
        let now = CACurrentMediaTime()
        let row = e.renderObject as? CALayer
        if let s = revealSession, s.element !== e || s.row !== row {
            revealSession = nil
            closeOther(s, now)
        }
        if revealSession == nil, let i = closingReveals.firstIndex(where: { $0.element === e && $0.row === row }) {
            revealSession = closingReveals.remove(at: i)
        }
        if let s = revealSession {
            guard s.motion.state != .filling, !s.delivering, !s.closingAfterOptionsUpdate else { return false }
            s.catchUp(to: now)
            let moving = abs(s.motion.body.value) >= 0.1 || abs(s.motion.body.velocity) >= 5
            if !moving && (direction > 0 ? 1 : -1) != s.direction {
                finishReveal(s)
            }
        }
        if revealSession == nil {
            guard let row = e.renderObject as? CALayer, row.superlayer != nil else { return false }
            guard case let .record(rec) = e.style.reveal else { return false }
            let lists = LoomSwipeOptionLists(rec)
            let r = lists.options(direction: direction, rightToLeft: e.rightToLeft, theme: theme)
            guard !r.isEmpty else { return false }
            let theme = self.theme
            let surface = rec["surface"].flatMap { ColorRef($0) }.flatMap { theme.colorOrNil($0) }.map { ($0, CGFloat(rec["surfaceRadius"]?.asDouble ?? 14), CGFloat(rec["surfaceInset"]?.asDouble ?? 3)) }
            let session = LoomSwipeSession(element: e, row: row, direction: direction > 0 ? 1 : -1, optionLists: lists, options: r, images: { theme.images?($0) }, animatedIcon: makeRevealIcon, pills: rec["style"]?.asString == "pills", surface: surface, scale: window?.loomRasterScale ?? 2, trailingInset: CGFloat(rec["trailingInset"]?.asDouble ?? 0))
            _ = session.syncNativeViews(revealNativeViews(in: e))
            revealSession = session
        }
        guard let s = revealSession else { return false }
        s.completion = nil
        s.tracking = true
        s.motion.begin(highlightAlpha: 0)
        s.samples = LoomSwipeSamples()
        s.lastTranslation = 0
        updateReveal(translation: 0)
        return true
    }

    public func updateReveal(translation: CGFloat, velocity: CGFloat? = nil) {
        if let d = swipeDrag {
            updateSwipeDrag(d, translation: translation, velocity: velocity)
            return
        }
        guard let s = revealSession, s.motion.state == .dragging else { return }
        let now = CACurrentMediaTime()
        s.catchUp(to: now)
        s.lastTranslation = translation
        let sampled = revealSampleClock()
        s.samples.add(translation, at: sampled)
        let v = velocity ?? s.samples.velocity(at: sampled)
        let wasArmed = s.motion.isArmed
        s.motion.change(translation: Double(translation * s.direction), velocity: Double(v * s.direction), distanceFromCommitEdge: .greatestFiniteMagnitude, reduceMotion: NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
        if wasArmed != s.motion.isArmed { NSHapticFeedbackManager.defaultPerformer.perform(.alignment, performanceTime: .now) }
        settleReveal(s, now)
    }

    public func endReveal(translation: CGFloat, velocity: CGFloat? = nil, cancelled: Bool = false) {
        if swipeDrag != nil {
            finishSwipeDrag(translation: translation, velocity: velocity, cancelled: cancelled)
            return
        }
        guard let s = revealSession, s.motion.state == .dragging else { return }
        let now = CACurrentMediaTime()
        s.catchUp(to: now)
        let v = velocity ?? s.samples.velocity(at: revealSampleClock())
        s.samples = LoomSwipeSamples()
        s.tracking = false
        let commit = s.motion.end(translation: Double(translation * s.direction), velocity: Double(v * s.direction), cancelled: cancelled, animated: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
        if commit, let option = s.primary, deliverReveal(s, option) { return }
        settleReveal(s, now)
    }

    func closeOther(_ s: LoomSwipeSession, _ now: CFTimeInterval) {
        closingReveals.append(s)
        guard s.motion.state != .filling else { return }
        s.catchUp(to: now)
        s.tracking = false
        s.completion = nil
        s.closingAfterOptionsUpdate = false
        s.pressed = nil
        s.motion.settle(to: 0, velocity: s.motion.body.velocity, animated: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
        settleReveal(s, now)
    }

    func isLiveReveal(_ s: LoomSwipeSession) -> Bool {
        revealSession === s || closingReveals.contains { $0 === s }
    }

    func finishAllReveals() {
        revealWheelGesture = .idle
        revealWheelCandidate = nil
        finishSwipeDrag(cancelled: true)
        if let s = revealSession { finishReveal(s) }
        for s in closingReveals { finishReveal(s) }
    }

    public func closeReveal(animated: Bool = true) {
        if swipeDrag != nil { finishSwipeDrag(cancelled: true) }
        guard let s = revealSession, s.motion.state != .filling else { return }
        let now = CACurrentMediaTime()
        s.catchUp(to: now)
        s.tracking = false
        s.completion = nil
        s.closingAfterOptionsUpdate = false
        s.motion.settle(to: 0, velocity: s.motion.body.velocity, animated: animated && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
        settleReveal(s, now)
    }

    public func fillReveal() {
        guard let s = revealSession else { return }
        let now = CACurrentMediaTime()
        s.catchUp(to: now)
        s.tracking = false
        s.completion = { [weak self, weak s] in
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
                guard let self = self, let s = s, self.isLiveReveal(s), s.motion.state == .filling else { return }
                let now = CACurrentMediaTime()
                s.catchUp(to: now)
                s.motion.settle(to: 0, velocity: 0, animated: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
                self.settleReveal(s, now)
            }
        }
        s.motion.settle(to: Double(s.size.width + 74), velocity: s.motion.body.velocity, animated: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion, filling: true)
        settleReveal(s, now)
    }

    func settleReveal(_ s: LoomSwipeSession, _ now: CFTimeInterval) {
        s.view = self
        s.render(now: now)
    }

    func restReveal(_ s: LoomSwipeSession) {
        if s.motion.state == .closed {
            finishReveal(s)
            return
        }
        if s.motion.isAtRest {
            s.dropAnimations()
            if let c = s.completion {
                s.completion = nil
                c()
            }
        } else {
            settleReveal(s, s.time)
        }
    }

    func finishReveal(_ s: LoomSwipeSession) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        s.detach()
        CATransaction.commit()
        s.generation += 1
        s.invalidateTimer()
        if revealSession === s { revealSession = nil }
        closingReveals.removeAll { $0 === s }
    }

    @discardableResult private func deliverReveal(_ s: LoomSwipeSession, _ option: LoomSwipeOption) -> Bool {
        guard !s.delivering, !s.closingAfterOptionsUpdate, s.motion.state != .filling, let e = s.element else { return false }
        s.delivering = true
        if option.fill {
            fillReveal()
        } else if option.closeOnUpdate {
            s.closingAfterOptionsUpdate = true
            settleReveal(s, CACurrentMediaTime())
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self, weak s] in
                guard let self, let s, self.revealSession === s, s.closingAfterOptionsUpdate else { return }
                self.closeReveal()
            }
        } else {
            closeReveal(animated: true)
        }
        if let a = e.style.onReveal { runtime.perform(action: a, on: e, arguments: [.string(option.id)]) }
        s.delivering = false
        return true
    }

    private func revealButton(_ s: LoomSwipeSession, _ p: CGPoint) -> Int? {
        guard s.container.superlayer != nil else { return nil }
        let presentation = s.motion.isAtRest ? nil : s.container.presentation()
        let drawingLayer = presentation ?? s.container
        let coordinateSpace = presentation == nil ? content : content.presentation() ?? content
        let local = drawingLayer.convert(p, from: coordinateSpace)
        guard drawingLayer.bounds.contains(local) else { return nil }
        let order = s.direction > 0 ? Array(s.buttons.indices) : Array(s.buttons.indices.reversed())
        for i in order {
            let slot = s.buttons[i].slot
            let drawingSlot = presentation == nil ? slot : slot.presentation() ?? slot
            if drawingSlot.opacity > 0.1 && drawingSlot.sublayerTransform.m11 > 0.3 && drawingSlot.frame.contains(local) { return i }
        }
        return nil
    }

    private func highlightReveal(_ b: LoomSwipeButton, _ on: Bool) {
        guard b.highlighted != on else { return }
        b.highlighted = on
        let from = b.highlight.presentation()?.opacity ?? b.highlight.opacity
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        b.highlight.removeAnimation(forKey: "opacity")
        b.highlight.opacity = on ? 1 : 0
        if !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            let a = CABasicAnimation(keyPath: "opacity")
            a.fromValue = from
            a.toValue = on ? 1 : 0
            a.duration = on ? 0.08 : 0.18
            a.timingFunction = CAMediaTimingFunction(name: .easeOut)
            b.highlight.add(a, forKey: "opacity")
        }
        CATransaction.commit()
    }

    func revealMouseDown(_ p: CGPoint) -> Bool {
        guard let s = revealSession, !s.tracking else { return false }
        if let i = revealButton(s, p) {
            s.pressed = i
            highlightReveal(s.buttons[i], true)
            return true
        }
        let inside = s.element.map { drawnContains($0, p) } ?? false
        closeReveal(animated: true)
        return inside
    }

    func revealMouseDragged(_ p: CGPoint) -> Bool {
        guard let s = revealSession, let i = s.pressed, i < s.buttons.count else { return false }
        highlightReveal(s.buttons[i], revealButton(s, p) == i)
        return true
    }

    func revealMouseUp(_ p: CGPoint) -> Bool {
        guard let s = revealSession, let i = s.pressed else { return false }
        s.pressed = nil
        for b in s.buttons { highlightReveal(b, false) }
        if revealButton(s, p) == i, i < s.options.count { deliverReveal(s, s.options[i]) }
        return true
    }

    public func handleRevealScrollWheel(_ event: NSEvent, at point: CGPoint?) -> Bool {
        let phase = event.phase
        let momentum = event.momentumPhase
        if !momentum.isEmpty {
            if case .tracking = revealWheelGesture { return true }
            guard case .suppressingMomentum = revealWheelGesture else { return false }
            if momentum.contains(.ended) || momentum.contains(.cancelled) { revealWheelGesture = .idle }
            return true
        }
        if phase == .mayBegin {
            return !requiresHorizontalRevealStart && point.flatMap { revealElement(at: $0) } != nil
        }
        let dy = event.scrollingDeltaY
        let dx = revealWheelDelta(event)
        if phase == .began {
            if case .tracking = revealWheelGesture { closeReveal() }
            revealWheelGesture = .idle
            let canStart = !requiresHorizontalRevealStart || (dy == 0 && dx != 0)
            revealWheelCandidate = canStart ? point.flatMap { revealElement(at: $0) } : nil
        } else if case let .tracking(translation, skipsNextChange) = revealWheelGesture {
            switch phase {
            case .changed:
                let next = skipsNextChange ? translation : translation + dx
                revealWheelGesture = .tracking(translation: next, skipsNextChange: false)
                updateReveal(translation: next)
                onClaimedRevealScroll?(event)
            case .stationary:
                onClaimedRevealScroll?(event)
            case .ended, .cancelled:
                let delta = !requiresHorizontalRevealStart && phase == .ended ? dx : 0
                revealWheelGesture = requiresHorizontalRevealStart ? .idle : .suppressingMomentum
                if delta != 0 { updateReveal(translation: translation + delta) }
                endReveal(translation: translation + delta, cancelled: !requiresHorizontalRevealStart && phase == .cancelled)
                return !requiresHorizontalRevealStart
            default: break
            }
            return true
        }
        if requiresHorizontalRevealStart, phase == .ended || phase == .cancelled { return false }
        guard revealSession != nil || revealWheelCandidate != nil else { return false }
        let vertical = dy != 0 && abs(dy) >= abs(dx)
        guard let row = revealWheelCandidate else {
            if vertical && isRevealOpen { closeReveal() }
            return false
        }
        if dx == 0 && dy == 0 {
            if phase == .began, let point {
                revealWheelGesture = .waitingForDirection(began: event, point: point)
                return true
            }
            if phase == .changed || phase == .stationary { return true }
        }
        revealWheelCandidate = nil
        let direction: CGFloat = dx > 0 ? 1 : -1
        if (phase == .began || phase == .changed), abs(dx) > abs(dy),
           revealSession?.element === row || allowsRevealDirection?(row.rightToLeft ? -direction : direction) != false,
           beginReveal(row, direction: direction) {
            pendingReveal = nil
            layerScroll?.yieldTouch()
            let translation = requiresHorizontalRevealStart ? 0 : dx
            revealWheelGesture = .tracking(translation: translation, skipsNextChange: requiresHorizontalRevealStart)
            if !requiresHorizontalRevealStart { updateReveal(translation: translation) }
            onClaimedRevealScroll?(event)
            return true
        }
        if case let .waitingForDirection(began, beganPoint) = revealWheelGesture {
            revealWheelGesture = .idle
            if vertical { scrollWheelAfterReveal(began, at: beganPoint) }
        }
        if vertical && isRevealOpen { closeReveal() }
        return false
    }

    private func revealWheelDelta(_ event: NSEvent) -> CGFloat {
        let inverted = revealScrollInverted?() ?? LoomView.isScrollInverted
        return inverted ? event.scrollingDeltaX : -event.scrollingDeltaX
    }

    func syncReveal() {
        if let s = revealSession { syncReveal(s) }
        for s in closingReveals { syncReveal(s) }
    }

    func syncReveal(_ s: LoomSwipeSession) {
        guard let e = s.element, let row = s.row, e.renderObject as? CALayer === row, row.superlayer != nil else {
            finishReveal(s)
            return
        }
        let nativesChanged = s.syncNativeViews(revealNativeViews(in: e))
        guard row.bounds.size == s.rowSize else {
            finishReveal(s)
            return
        }
        guard !e.style.disabled, e.style.onReveal != nil, case let .record(record) = e.style.reveal else { finishReveal(s); return }
        let lists = LoomSwipeOptionLists(record)
        if s.optionLists != lists {
            let updated = lists.options(direction: s.direction, rightToLeft: e.rightToLeft, theme: theme)
            guard s.matchesOptionStructure(updated) else { finishReveal(s); return }
            s.optionLists = lists
            if updated != s.options {
                let now = CACurrentMediaTime()
                s.catchUp(to: now)
                s.replaceOptions(updated, images: { theme.images?($0) }, animatedIcon: makeRevealIcon, animated: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
                if s.closingAfterOptionsUpdate { closeReveal() } else { settleReveal(s, now) }
                return
            }
            if s.closingAfterOptionsUpdate {
                closeReveal()
                return
            }
        }
        let offsetChanged = s.applied.first.flatMap { $0 }.map { $0.a != row.transform.m41 } ?? false
        let expectedParent = s.containerFollowsRow ? row : row.superlayer
        let expectedSurfaceParent = s.surfaceFollowsRow ? row : row.superlayer
        let surfaceMoved = s.surface.map { $0.superlayer !== expectedSurfaceParent } ?? false
        guard nativesChanged || offsetChanged || !s.surfaceFollowsRow && s.rowOrigin != s.appliedOrigin || s.container.superlayer !== expectedParent || surfaceMoved || s.rest != nil && !s.motion.isAtRest && (s.probeLayer.map { $0.animation(forKey: s.probeKey) == nil } ?? false) else { return }
        let now = CACurrentMediaTime()
        s.catchUp(to: now)
        settleReveal(s, now)
    }

    private func revealNativeViews(in element: Element) -> [NSView] {
        var views: [NSView] = []
        func collect(_ element: Element) {
            if let view = nativeControl(for: element)?.view ?? textField(for: element), view.superview != nil {
                view.wantsLayer = true
                views.append(view)
            }
            for child in element.children { collect(child) }
        }
        collect(element)
        return views
    }
}
