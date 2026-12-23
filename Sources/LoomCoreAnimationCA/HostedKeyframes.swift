import AppKit
import LoomCore
import LoomCoreAnimation

public enum LoomHostedKeyframes {
    public static let tracks: [String] = ["x", "y", "width", "height", "cornerRadius", "opacity", "strokeEnd"]
    public static let strokeMaskName = "loom.hostedStrokeMask"

    private static func keyPath(_ track: String) -> String {
        switch track {
        case "x", "y": return "position"
        case "width": return "bounds.size.width"
        case "height": return "bounds.size.height"
        default: return track
        }
    }

    private static func frame(_ value: Double, track: String) -> Any {
        switch track {
        case "x": return NSValue(point: NSPoint(x: value, y: 0))
        case "y": return NSValue(point: NSPoint(x: 0, y: value))
        case "strokeEnd": return NSNumber(value: min(1, max(0, value)))
        default: return NSNumber(value: value)
        }
    }

    @discardableResult
    public static func run(_ value: Value, on layer: CALayer, key: String, timing: CAMediaTimingFunction? = nil, color: ((Double) -> CGColor)? = nil, completion: (() -> Void)? = nil) -> Bool {
        guard case let .record(record) = value, let requested = record["duration"]?.asDouble, requested > 0,
              let frames = LoomKeyframes.parse(value) else { return false }
        var channels: [(track: String, path: String, values: [Any], additive: Bool)] = []
        let absolute = record["absolute"]?.isTruthy == true
        if absolute {
            if let x = frames.values["x"], let y = frames.values["y"], x.count == y.count {
                channels.append(("position", "position", zip(x, y).map { NSValue(point: CGPoint(x: $0, y: $1)) }, false))
            }
            if let w = frames.values["width"], let h = frames.values["height"], w.count == h.count {
                channels.append(("bounds", "bounds", zip(w, h).map { NSValue(rect: CGRect(x: 0, y: 0, width: max(0, $0), height: max(0, $1))) }, false))
            }
        }
        if let matrices = frames.lists["matrix"] {
            let values = matrices.compactMap { CATransform3D(loom: $0).map { NSValue(caTransform3D: $0) } }
            channels.append(("transform", "transform", values, false))
        } else if let scales = frames.values["scale"] {
            channels.append(("transform", "transform", scales.map { NSValue(caTransform3D: CATransform3DMakeScale($0, $0, 1)) }, false))
        }
        for track in tracks {
            if absolute && ["x", "y", "width", "height"].contains(track) { continue }
            guard let numbers = frames.values[track] else { continue }
            channels.append((track, keyPath(track), numbers.map { frame($0, track: track) }, track == "x" || track == "y"))
        }
        if let color, let progress = frames.params["color"] {
            let path = layer is CAShapeLayer ? "fillColor" : "backgroundColor"
            channels.append(("color", path, progress.map(color), false))
        }
        if let gradient = layer as? CAGradientLayer {
            if let x = frames.params["endX"], let y = frames.params["endY"], x.count == y.count {
                let points = zip(x, y).map { NSValue(point: CGPoint(x: $0, y: $1)) }
                channels.append(("endPoint", "endPoint", points, false))
                if let point = points.last { gradient.endPoint = point.pointValue }
            }
            if let stops = frames.lists["gradientStops"], let count = gradient.colors?.count {
                let values = stops.map { ($0.asList ?? []).compactMap { $0.asDouble }.map { NSNumber(value: min(1, max(0, $0))) } }
                if count > 0 && values.allSatisfy({ $0.count == count }) {
                    channels.append(("gradientStops", "locations", values, false))
                    gradient.locations = values.last
                }
            }
        }
        let present = channels.map(\.track)
        guard !present.isEmpty else { return false }
        var mask: CAShapeLayer?
        if present.contains("strokeEnd") {
            guard layer.mask == nil || layer.mask?.name == strokeMaskName, layer.bounds.width > 0, case let .record(spec)? = record["strokeMask"],
                  let data = spec["path"]?.asString, let path = LoomPathData.path(data) else { return false }
            let box = CGFloat(max(1, spec["box"]?.asDouble ?? Double(layer.bounds.width)))
            let scale = layer.bounds.width / box
            let scaled = CGMutablePath()
            scaled.addPath(path, transform: CGAffineTransform(scaleX: scale, y: scale))
            let shape = CAShapeLayer()
            shape.name = strokeMaskName
            shape.frame = layer.bounds
            shape.path = scaled
            shape.fillColor = nil
            shape.strokeColor = CGColor(gray: 0, alpha: 1)
            shape.lineWidth = CGFloat(spec["lineWidth"]?.asDouble ?? 1) * scale
            shape.lineCap = .round
            shape.lineJoin = .round
            mask = shape
        }
        let keep = record["keep"]?.isTruthy == true
        let timeline = timing ?? LoomTiming.parse(record["timelineCurve"]).map(LoomCurve.timingFunction)
        let curves = LoomKeyframeTiming(frames)
        let now = CACurrentMediaTime()
        let isolated = mask != nil || timeline != nil
        if isolated {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            if let timeline { CATransaction.setAnimationTimingFunction(timeline) }
        }
        defer { if isolated { CATransaction.commit() } }
        for (track, path, values, additive) in channels {
            let host: CALayer = track == "strokeEnd" ? (mask ?? layer) : layer
            let animation = CAKeyframeAnimation(keyPath: path)
            animation.values = values
            if let times = frames.times, times.count == values.count { animation.keyTimes = times.map { NSNumber(value: $0) } }
            animation.calculationMode = .linear
            animation.timingFunction = timeline
            if timeline == nil { animation.timingFunctions = curves.functions(for: track, values: values.count) }
            animation.isAdditive = additive
            animation.duration = frames.duration
            if frames.delay > 0 || frames.since != nil {
                animation.beginTime = host.convertTime(frames.since ?? now, from: nil) + frames.delay
                animation.fillMode = .backwards
            }
            if keep {
                animation.fillMode = animation.fillMode == .backwards ? .both : .forwards
                animation.isRemovedOnCompletion = false
            }
            let name = !absolute && present.count == 1 ? key : key + "." + track
            if track == present.last, let completion { animation.delegate = LoomAnimationCompletion { _ in completion() } }
            host.add(animation, forKey: name)
        }
        if let mask {
            layer.mask = mask
            if keep, let last = frames.values["strokeEnd"]?.last, last < 1 { return true }
            let release = frames.delay + frames.duration + 0.05
            DispatchQueue.main.asyncAfter(deadline: .now() + release) { [weak layer, weak mask] in
                guard let layer, let mask, layer.mask === mask else { return }
                CATransaction.begin()
                CATransaction.setDisableActions(true)
                layer.mask = nil
                CATransaction.commit()
            }
        }
        return true
    }
}

public extension LoomHostedKeyframes {
    static func clip(_ layer: CALayer, size: CGSize, style: LoomRecord) {
        guard let value = style["corners"], let corners = LoomCornerRadii(value, fallback: 0) else { return }
        let mask = layer.mask as? LoomPathMask ?? LoomPathMask()
        let box = CGRect(origin: .zero, size: size)
        let path = corners.path(box)
        let (duration, curve) = LoomCurve.parse(style["animation"] ?? .null)
        if path == mask.path && duration > 0 { return }
        let from = mask.presentation()?.path ?? mask.path
        mask.removeAnimation(forKey: "path")
        mask.path = path
        if layer.mask !== mask { layer.mask = mask }
        if let from, from != path, duration > 0, let curve {
            mask.add(curve.animation(keyPath: "path", from: from, to: path), forKey: "path")
        }
    }

    static func transition(_ spec: LoomRecord, on layer: CALayer, key: String) {
        guard spec["transition"]?.asString == "fade", let duration = spec["duration"]?.asDouble, duration > 0 else { return }
        let transition = CATransition()
        transition.type = .fade
        transition.duration = min(duration, 60)
        transition.timingFunction = LoomTiming.parse(spec["curve"]).map(LoomCurve.timingFunction)
        layer.add(transition, forKey: key)
    }

    static func sequence(_ spec: LoomRecord, frames: [CGImage], on layer: CALayer, key: String) {
        layer.removeAnimation(forKey: key)
        guard !frames.isEmpty else { layer.contents = nil; return }
        let index = min(frames.count - 1, max(0, spec["frame"]?.asInt ?? 0))
        layer.contents = frames[index]
        guard frames.count > 1, let duration = spec["duration"]?.asDouble, duration.isFinite, duration > 0 else { return }
        let animation = CAKeyframeAnimation(keyPath: "contents")
        animation.values = frames
        animation.calculationMode = .discrete
        animation.duration = duration
        if spec["repeat"]?.isTruthy == true {
            animation.repeatCount = .infinity
            animation.isRemovedOnCompletion = false
        }
        if let since = spec["since"]?.asDouble, since.isFinite {
            animation.beginTime = layer.convertTime(since, from: nil)
        }
        if let offset = spec["offset"]?.asDouble, offset.isFinite { animation.timeOffset = offset }
        layer.add(animation, forKey: key)
    }
}

public extension LoomModifierFlags {
    init(_ flags: NSEvent.ModifierFlags) { self.init(rawValue: flags.rawValue) }
}

public extension LoomEventPhase {
    init(_ phase: NSEvent.Phase) { self.init(rawValue: phase.rawValue) }
}

public extension LoomEventKind {
    private var policyCode: Int {
        switch self {
        case .primaryDown: return 0
        case .primaryDragged: return 1
        case .primaryUp: return 2
        case .secondaryDown: return 3
        case .secondaryDragged: return 4
        case .secondaryUp: return 5
        case .otherDown: return 6
        case .otherDragged: return 7
        case .otherUp: return 8
        case .moved: return 9
        case .entered: return 10
        case .exited: return 11
        case .scroll: return 12
        case .magnify: return 13
        case .smartMagnify: return 14
        case .rotate: return 15
        case .swipe: return 16
        case .keyDown: return 17
        case .keyUp: return 18
        case .modifiersChanged: return 19
        case .other: return 20
        }
    }

    init(_ type: NSEvent.EventType) {
        switch LoomInputEventsPolicy.kindCode(rawValue: Int(type.rawValue)) {
        case 0: self = .primaryDown
        case 1: self = .primaryDragged
        case 2: self = .primaryUp
        case 3: self = .secondaryDown
        case 4: self = .secondaryDragged
        case 5: self = .secondaryUp
        case 6: self = .otherDown
        case 7: self = .otherDragged
        case 8: self = .otherUp
        case 9: self = .moved
        case 10: self = .entered
        case 11: self = .exited
        case 12: self = .scroll
        case 13: self = .magnify
        case 14: self = .smartMagnify
        case 15: self = .rotate
        case 16: self = .swipe
        case 17: self = .keyDown
        case 18: self = .keyUp
        case 19: self = .modifiersChanged
        default: self = .other
        }
    }

    static func mask(_ wanted: Set<LoomEventKind>) -> NSEvent.EventTypeMask {
        let codes = Set(wanted.map(\.policyCode))
        return LoomInputEventsPolicy.eventTypes(for: codes).reduce(into: NSEvent.EventTypeMask()) {
            if let type = NSEvent.EventType(rawValue: UInt($1)) { $0.insert(NSEvent.EventTypeMask(type: type)) }
        }
    }
}

extension NSEvent: LoomInputEvent {
    public var eventKind: LoomEventKind { LoomEventKind(type) }
    public var eventWindow: LoomHostWindow? { window }
    public var eventPhase: LoomEventPhase { LoomEventPhase(phase) }
    public var eventMomentum: LoomEventPhase { LoomEventPhase(momentumPhase) }
    public var eventModifiers: LoomModifierFlags { LoomModifierFlags(modifierFlags) }

    public var rawScrollDelta: (x: Double, y: Double, count: Int) {
        guard let source = cgEvent else { return (Double(scrollingDeltaX), Double(scrollingDeltaY), 0) }
        return LoomInputEventsPolicy.rawScrollDelta(axis2: source.getIntegerValueField(.scrollWheelEventPointDeltaAxis2), axis1: source.getIntegerValueField(.scrollWheelEventPointDeltaAxis1), count: source.getIntegerValueField(.scrollWheelEventScrollCount), fallbackX: Double(scrollingDeltaX), fallbackY: Double(scrollingDeltaY))
    }
}

private final class EventMonitor: LoomEventMonitor {
    private var token: Any?

    init(_ token: Any?) { self.token = token }

    func cancel() {
        guard let token else { return }
        self.token = nil
        NSEvent.removeMonitor(token)
    }

    deinit { cancel() }
}

private final class NotificationMonitor: LoomEventMonitor {
    private let center: NotificationCenter
    private var tokens: [NSObjectProtocol] = []
    private var restore: (() -> Void)?

    init(_ center: NotificationCenter = .default, restore: (() -> Void)? = nil) { (self.center, self.restore) = (center, restore) }

    func observe(_ names: [Notification.Name], of object: AnyObject? = nil, on queue: OperationQueue? = nil, _ action: @escaping (Notification) -> Void) {
        tokens += names.map { center.addObserver(forName: $0, object: object, queue: queue, using: action) }
    }

    func cancel() {
        tokens.forEach(center.removeObserver)
        tokens = []
        restore?()
        restore = nil
    }

    deinit { cancel() }
}

public extension LoomPointerCapture {
    static let system = LoomPointerCapture(lock: {
        NSCursor.hide()
        _ = CGAssociateMouseAndMouseCursorPosition(0)
    }, unlock: {
        _ = CGAssociateMouseAndMouseCursorPosition(1)
        NSCursor.unhide()
    })
}

public enum LoomHostCursor {
    public static func named(_ name: String) -> NSCursor? {
        switch name {
        case "arrow": return .arrow
        case "pointingHand", "pointer": return .pointingHand
        case "iBeam", "text": return .iBeam
        case "iBeamVertical": return .iBeamCursorForVerticalLayout
        case "crosshair": return .crosshair
        case "openHand": return .openHand
        case "closedHand": return .closedHand
        case "resizeLeftRight": return .resizeLeftRight
        case "resizeUpDown": return .resizeUpDown
        case "resizeLeft": return .resizeLeft
        case "resizeRight": return .resizeRight
        case "resizeUp": return .resizeUp
        case "resizeDown": return .resizeDown
        case "operationNotAllowed": return .operationNotAllowed
        case "dragCopy": return .dragCopy
        case "dragLink": return .dragLink
        case "contextualMenu": return .contextualMenu
        case "disappearingItem": return .disappearingItem
        case "resizeNorthWestSouthEast": return system("_windowResizeNorthWestSouthEastCursor")
        case "resizeNorthEastSouthWest": return system("_windowResizeNorthEastSouthWestCursor")
        default: return nil
        }
    }

    private static func system(_ selector: String) -> NSCursor? {
        let sel = NSSelectorFromString(selector)
        guard NSCursor.responds(to: sel) else { return nil }
        return NSCursor.perform(sel)?.takeUnretainedValue() as? NSCursor
    }
}

public enum LoomHostPasteboard {
    public static func copy(_ text: String) {
        let board = NSPasteboard.general
        board.clearContents()
        board.declareTypes([.string], owner: nil)
        board.setString(text, forType: .string)
    }
}

public struct LoomAppKitInput: LoomInputHost {
    public init() {}

    public var modifiers: LoomModifierFlags { LoomModifierFlags(NSEvent.modifierFlags) }

    public var reducesMotion: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
    public var reducesTransparency: Bool { NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency }

    public func onAccessibilityChange(_ action: @escaping () -> Void) -> LoomEventMonitor {
        let monitor = NotificationMonitor(NSWorkspace.shared.notificationCenter)
        monitor.observe([NSWorkspace.accessibilityDisplayOptionsDidChangeNotification], on: .main) { _ in action() }
        return monitor
    }

    public var isActive: Bool { NSApp?.isActive == true }
    public var eventTime: TimeInterval { NSApp?.currentEvent?.timestamp ?? LoomHostClock.now }

    public func hasModal(over window: LoomHostWindow) -> Bool {
        (window as? NSWindow)?.attachedSheet != nil || NSApp?.modalWindow != nil
    }

    public func capturePointer(in window: LoomHostWindow, lost: @escaping () -> Void) -> LoomEventMonitor {
        let window = window as? NSWindow, enablesMoves = window?.acceptsMouseMovedEvents == false
        if enablesMoves { window?.acceptsMouseMovedEvents = true }
        let monitor = NotificationMonitor { [weak window] in if LoomInputEventsPolicy.restoresMouseMovedEvents(wasDisabled: enablesMoves) { window?.acceptsMouseMovedEvents = false } }
        monitor.observe([NSWindow.didResignKeyNotification, NSWindow.willBeginSheetNotification, NSWindow.willCloseNotification, NSWindow.didMiniaturizeNotification],
                        of: window, on: .main) { notification in
            if LoomInputEventsPolicy.losesCapture(windowResignedKey: notification.name == NSWindow.didResignKeyNotification,
                                                  sheetWillBegin: notification.name == NSWindow.willBeginSheetNotification,
                                                  windowWillClose: notification.name == NSWindow.willCloseNotification,
                                                  windowMiniaturized: notification.name == NSWindow.didMiniaturizeNotification,
                                                  windowVisible: true, applicationResigned: false, applicationWillTerminate: false) { lost() }
        }
        monitor.observe([NSWindow.didChangeOcclusionStateNotification], of: window, on: .main) { [weak window] _ in
            if LoomInputEventsPolicy.losesCapture(windowResignedKey: false, sheetWillBegin: false, windowWillClose: false,
                                                  windowMiniaturized: false, windowVisible: window?.occlusionState.contains(.visible) == true,
                                                  applicationResigned: false, applicationWillTerminate: false) { lost() }
        }
        monitor.observe([NSApplication.willResignActiveNotification, NSApplication.didResignActiveNotification, NSApplication.willTerminateNotification], on: .main) { notification in
            if LoomInputEventsPolicy.losesCapture(windowResignedKey: false, sheetWillBegin: false, windowWillClose: false, windowMiniaturized: false,
                                                  windowVisible: true, applicationResigned: notification.name == NSApplication.willResignActiveNotification || notification.name == NSApplication.didResignActiveNotification,
                                                  applicationWillTerminate: notification.name == NSApplication.willTerminateNotification) { lost() }
        }
        return monitor
    }

    public func onDeactivation(_ action: @escaping () -> Void) -> LoomEventMonitor {
        let monitor = NotificationMonitor()
        monitor.observe([NSApplication.didResignActiveNotification]) { _ in action() }
        return monitor
    }

    public func onKeyLoss(of window: LoomHostWindow, _ action: @escaping () -> Void) -> LoomEventMonitor {
        let monitor = NotificationMonitor()
        monitor.observe([NSWindow.didResignKeyNotification], of: window, on: .main) { _ in action() }
        return monitor
    }

    public func monitor(_ kinds: Set<LoomEventKind>, _ consumes: @escaping (LoomInputEvent) -> Bool) -> LoomEventMonitor {
        EventMonitor(NSEvent.addLocalMonitorForEvents(matching: LoomEventKind.mask(kinds)) { consumes($0) ? nil : $0 })
    }
}

extension LoomSlide {
    package static func fadeTiming(spring: Bool, timing: CAMediaTimingFunction) -> CAMediaTimingFunction {
        spring ? CAMediaTimingFunction(name: .easeOut) : timing
    }

    package static func position(from: CGPoint, to: CGPoint, spring: Bool, duration: Double, timing: CAMediaTimingFunction) -> CABasicAnimation {
        let a = spring ? LoomNativeMotion.gentleSpring("position", duration: duration) : LoomNativeMotion.basic("position", duration: duration, timing: timing)
        a.isAdditive = true
        a.fromValue = NSValue(point: from)
        a.toValue = NSValue(point: to)
        return a
    }
}

package struct LoomNativeMotion {
    private let enter: LoomTransition.Side
    package let exit: LoomTransition.Side?
    private let owner: Element

    private init(_ owner: Element) {
        self.owner = owner
        let transition = LoomTransition(owner.style.transition)
        enter = transition.enter
        exit = transition.exit
    }

    package static func owner(_ e: Element) -> LoomNativeMotion? { LoomHostedMotion.owner(of: e).map(LoomNativeMotion.init) }

    package var duration: Double { LoomSideMotion.duration(owner.style.animation) }

    package var curve: LoomCurve? { LoomHostedMotion.moveCurve(of: owner) }

    package func move(_ view: NSView, to frame: CGRect) {
        Self.animate(view, to: frame, duration: duration, timing: LoomCurve.timingFunction(LoomSideMotion.timing(ofView: owner.style.animationCurve)))
    }

    fileprivate static func basic(_ keyPath: String, duration: Double, timing: CAMediaTimingFunction) -> CABasicAnimation {
        let a = CABasicAnimation(keyPath: keyPath)
        a.duration = duration
        a.timingFunction = timing
        return a
    }

    fileprivate static func gentleSpring(_ keyPath: String, duration: Double) -> CABasicAnimation {
        let s = CASpringAnimation(keyPath: keyPath)
        s.mass = 3
        s.stiffness = 1000
        s.damping = 500
        s.duration = 0.5
        s.timingFunction = CAMediaTimingFunction(name: .linear)
        s.speed = Float(0.5 / max(0.001, duration))
        return s
    }

    private static func bouncySpring(_ keyPath: String, duration: Double) -> CABasicAnimation {
        let s = CASpringAnimation(keyPath: keyPath)
        s.mass = 5
        s.stiffness = 900
        s.damping = 88
        s.duration = s.settlingDuration
        s.speed = Float(s.settlingDuration / duration)
        return s
    }

    private static func animation(_ keyPath: String, _ pace: LoomHostedMotion.Pace, duration: Double, from: NSValue, to: NSValue) -> CABasicAnimation {
        let a: CABasicAnimation
        switch pace {
        case let .timing(timing): a = basic(keyPath, duration: duration, timing: timing.function)
        case .gentleSpring: a = gentleSpring(keyPath, duration: duration)
        case .bouncySpring: a = bouncySpring(keyPath, duration: duration)
        }
        a.fromValue = from
        a.toValue = to
        return a
    }

    private static func scaled(_ scale: CGFloat, in layer: CALayer, pivot: CGPoint? = nil) -> CATransform3D {
        let c = LoomHostedMotion.center(of: layer.bounds.size, anchor: layer.anchorPoint, pivot: pivot)
        return CATransform3DTranslate(CATransform3DScale(CATransform3DMakeTranslation(c.x, c.y, 0), scale, scale, 1), -c.x, -c.y, 0)
    }

    private static func opacity(from: Float, to: Float, _ fade: LoomHostedMotion.Fade) -> CABasicAnimation {
        let o = basic("opacity", duration: fade.duration, timing: fade.timing.function)
        o.fromValue = from
        o.toValue = to
        return o
    }

    package static func softFade(from: Float, to: Float) -> CABasicAnimation { opacity(from: from, to: to, LoomHostedMotion.softFade) }

    private static func isFlipped(_ view: NSView) -> Bool { view.superview?.isFlipped ?? true }

    package func appear(_ view: NSView, springPivot: () -> CGPoint?) {
        guard let motion = LoomHostedMotion(entering: enter, of: owner, size: view.bounds.size, flipped: Self.isFlipped(view)) else { return }
        view.wantsLayer = true
        guard let layer = view.layer else { return }
        if let slide = motion.slide {
            let move = Self.animation("position", slide.pace, duration: motion.duration, from: NSValue(point: slide.offset), to: NSValue(point: .zero))
            move.isAdditive = true
            layer.add(move, forKey: "loom.appear")
        }
        if let scale = motion.scale {
            let from = Self.scaled(scale.factor, in: layer, pivot: scale.aroundPivot ? springPivot() : nil)
            layer.add(Self.animation("transform", scale.pace, duration: motion.duration, from: NSValue(caTransform3D: from), to: NSValue(caTransform3D: layer.transform)), forKey: "loom.appear")
        }
        if let fade = motion.fade { layer.add(Self.opacity(from: 0, to: layer.opacity, fade), forKey: "loom.appearOpacity") }
    }

    package static func move(_ view: NSView, to frame: CGRect, curve: LoomCurve?) {
        guard let curve, curve.duration > 0 else {
            view.frame = frame
            return
        }
        switch curve.kind {
        case .spring:
            view.wantsLayer = true
            guard let layer = view.layer else {
                view.frame = frame
                return
            }
            let from = layer.presentation() ?? layer
            let position = from.position
            let bounds = from.bounds
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            view.frame = frame
            CATransaction.commit()
            layer.add(curve.animation(keyPath: "position", from: NSValue(point: position), to: NSValue(point: layer.position)), forKey: "position")
            layer.add(curve.animation(keyPath: "bounds", from: NSValue(rect: bounds), to: NSValue(rect: layer.bounds)), forKey: "bounds")
        case let .timing(name):
            animate(view, to: frame, duration: curve.duration, timing: curve.timingFunction(name))
        case let .bezier(a, b, c, d):
            animate(view, to: frame, duration: curve.duration, timing: CAMediaTimingFunction(controlPoints: Float(a), Float(b), Float(c), Float(d)))
        }
    }

    private static func animate(_ view: NSView, to frame: CGRect, duration: Double, timing: CAMediaTimingFunction) {
        NSAnimationContext.runAnimationGroup { ctx in
            ctx.duration = duration
            ctx.timingFunction = timing
            ctx.allowsImplicitAnimation = true
            view.animator().frame = frame
        }
    }

    package func leave(_ view: NSView, live: @escaping (NSView) -> Bool) {
        guard let exit, let layer = view.layer else {
            view.removeFromSuperview()
            return
        }
        let motion = LoomHostedMotion(leaving: exit, of: owner, size: view.bounds.size, flipped: Self.isFlipped(view))
        func retire(_ animation: CABasicAnimation, _ key: String) {
            animation.fillMode = .forwards
            animation.isRemovedOnCompletion = false
            layer.add(animation, forKey: key)
        }
        CATransaction.begin()
        CATransaction.setCompletionBlock { [weak view] in
            guard let view else { return }
            if !live(view) { view.removeFromSuperview() }
            view.layer?.removeAnimation(forKey: "loom.retire")
            view.layer?.removeAnimation(forKey: "loom.retireScale")
            view.layer?.removeAnimation(forKey: "loom.retireSlide")
        }
        if let slide = motion.slide {
            let move = Self.animation("position", slide.pace, duration: motion.duration, from: NSValue(point: .zero), to: NSValue(point: slide.offset))
            move.isAdditive = true
            retire(move, "loom.retireSlide")
        }
        if let fade = motion.fade { retire(Self.opacity(from: layer.presentation()?.opacity ?? layer.opacity, to: 0, fade), "loom.retire") }
        if let scale = motion.scale {
            retire(Self.animation("transform", scale.pace, duration: motion.duration, from: NSValue(caTransform3D: layer.transform), to: NSValue(caTransform3D: Self.scaled(scale.factor, in: layer))), "loom.retireScale")
        }
        CATransaction.commit()
    }
}
