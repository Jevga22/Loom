import AppKit
import LoomCore

public final class LoomPresentationHost: NSView {
    public var followsElementFrame = false
    private(set) var loadedForeground: CALayer?
    weak var owner: LoomView?
    weak var element: Element?

    var foreground: CALayer {
        if let loadedForeground { return loadedForeground }
        let created = CALayer()
        created.zPosition = 1
        layer?.addSublayer(created)
        loadedForeground = created
        return created
    }

    public override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
    }

    public required init?(coder: NSCoder) { fatalError() }

    public override var isFlipped: Bool { true }
    public override var wantsUpdateLayer: Bool { true }
    public override func updateLayer() {}
    public override func hitTest(_ point: NSPoint) -> NSView? {
        guard !isHidden, let owner, let element, element.rendered else { return nil }
        let local = convert(point, from: superview)
        guard bounds.contains(local) else { return nil }
        let inParent = CGPoint(x: local.x + element.frame.minX, y: local.y + element.frame.minY)
        if LoomView.foregroundHit(element, inParent) { return owner }
        if let hit = owner.resolveNativeHit(super.hitTest(point), point: point, root: self, rootHit: nil), hit !== self { return hit }
        return nil
    }
    public override func isAccessibilityElement() -> Bool { false }
}

final class LoomHostedPresentation {
    weak var element: Element?
    weak var host: LoomPresentationHost?
    weak var originalLayer: CALayer?
    var originalOffset: CGPoint = .zero

    init(element: Element, host: LoomPresentationHost) {
        self.element = element
        self.host = host
    }

    func originalFrame(in root: CALayer) -> CGRect? {
        guard let element, let originalLayer, Renderer.reaches(originalLayer, root) else { return nil }
        return originalLayer.convert(element.frame.offsetBy(dx: originalOffset.x, dy: originalOffset.y), to: root)
    }
}

extension LoomFlights {
    static var overlays: [ObjectIdentifier: LoomPresentationHost] = [:]
    static let dropKey = "loom.flight.drop"

    static func contentView(of window: LoomHostWindow) -> NSView? {
        (window as? NSWindow)?.contentView
    }

    static func unclippedHost(frame: CGRect) -> LoomPresentationHost {
        let host = LoomPresentationHost(frame: frame)
        host.layer?.masksToBounds = false
        return host
    }

    static func overlay(in window: LoomHostWindow) -> LoomPresentationHost? {
        guard let content = contentView(of: window) else { return nil }
        let key = ObjectIdentifier(window)
        if let existing = overlays[key], existing.superview === content {
            if content.subviews.last !== existing { content.addSubview(existing, positioned: .above, relativeTo: nil) }
            return existing
        }
        overlays[key]?.removeFromSuperview()
        let created = unclippedHost(frame: content.bounds)
        created.autoresizingMask = [.width, .height]
        content.addSubview(created, positioned: .above, relativeTo: nil)
        overlays[key] = created
        return created
    }

    static func releaseOverlay(_ window: LoomHostWindow?) {
        guard let window else { return }
        let key = ObjectIdentifier(window)
        guard let overlay = overlays[key], !registry.usesOverlay(of: window),
              overlay.layer?.sublayers?.contains(where: { $0.animation(forKey: dropKey) != nil }) != true else { return }
        overlay.removeFromSuperview()
        overlays[key] = nil
    }

    static func park(_ launch: LoomFlightLaunch, in window: LoomHostWindow) -> CALayer? {
        guard let snapshot = launch.snapshot, let overlay = overlay(in: window), let layer = overlay.layer else { return nil }
        let parked = CALayer()
        parked.contents = snapshot
        parked.contentsGravity = .resize
        parked.cornerRadius = launch.cornerRadius
        parked.masksToBounds = launch.cornerRadius > 0
        LoomLayerTransaction.still {
            parked.frame = overlay.convert(launch.snapshotFrame ?? launch.frame, from: nil)
            layer.addSublayer(parked)
        }
        return parked
    }

    static func fadeParked(_ parked: LoomHostLayer, _ drop: LoomFlightDrop, completion: @escaping () -> Void) {
        guard let parked = parked as? CALayer, parked.superlayer != nil else { return parked.removeFromSuperlayer() }
        CATransaction.begin()
        CATransaction.setCompletionBlock { [weak parked] in
            parked?.removeFromSuperlayer()
            completion()
        }
        let group = CAAnimationGroup()
        group.animations = dropAnimations(drop)
        group.duration = drop.span
        group.fillMode = .forwards
        group.isRemovedOnCompletion = false
        parked.add(group, forKey: dropKey)
        CATransaction.commit()
    }

    static func dropAnimations(_ drop: LoomFlightDrop) -> [CAAnimation] {
        drop.tracks.map { track in
            let animation = track.curve.animation(keyPath: track.keyPath, from: CGFloat(1), to: track.to)
            animation.fillMode = .forwards
            animation.isRemovedOnCompletion = false
            return animation
        }
    }
}

enum LoomFlightStandIns {
    struct Entry {
        weak var poster: CALayer?
        weak var image: ImageLayer?
        let until: CFTimeInterval
    }

    static let fadeKey = "loom.flight.standIn"
    static var entries: [Entry] = []
    static var polling = false

    static func watch(_ poster: CALayer, image: ImageLayer, until: CFTimeInterval) {
        entries.append(Entry(poster: poster, image: image, until: until))
        check()
    }

    static func check() {
        let now = CACurrentMediaTime()
        entries.removeAll { entry in
            guard let poster = entry.poster, let image = entry.image, poster.superlayer === image else {
                entry.poster?.removeFromSuperlayer()
                return true
            }
            guard now >= entry.until || hasVisiblePixels(image.contents) else { return false }
            fade(poster)
            return true
        }
        guard !entries.isEmpty, !polling else { return }
        polling = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
            polling = false
            check()
        }
    }

    static func fade(_ poster: CALayer) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        CATransaction.setCompletionBlock { [weak poster] in poster?.removeFromSuperlayer() }
        poster.opacity = 0
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = 1
        fade.toValue = 0
        fade.duration = 0.1
        fade.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        poster.add(fade, forKey: fadeKey)
        CATransaction.commit()
    }

    static func hasVisiblePixels(_ contents: Any?) -> Bool {
        guard let contents, CFGetTypeID(contents as CFTypeRef) == CGImage.typeID else { return false }
        let image = contents as! CGImage
        switch image.alphaInfo {
        case .none, .noneSkipFirst, .noneSkipLast:
            return true
        default:
            let size = 8
            let format = CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
            guard let sample = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: size * 4,
                                         space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: format) else { return false }
            sample.draw(image, in: CGRect(x: 0, y: 0, width: size, height: size))
            guard let made = sample.makeImage(), let data = made.dataProvider?.data as Data?, data.count >= size * size * 4 else { return false }
            return stride(from: 3, to: size * size * 4, by: 4).contains { data[$0] > 0 }
        }
    }
}

extension LoomView {
    public func attachImagePlaceholder(_ layer: CALayer, to element: Element, clip options: LoomImageOptions) -> Bool {
        guard let image = element.renderObject as? ImageLayer, image.owner === element else { return false }
        image.sublayers?.first(where: { $0.name == ImageLayer.placeholderName })?.removeFromSuperlayer()
        if options.hasCorners {
            let mask = CAShapeLayer()
            mask.frame = layer.bounds
            mask.path = LoomCornerRadii(options).path(mask.bounds)
            layer.mask = mask
        }
        layer.name = ImageLayer.placeholderName
        image.addSublayer(layer)
        return true
    }

    func standIn(_ snapshot: LoomPixelImage, inside target: Element, of arrival: LoomFlightArrival, until: CFTimeInterval) {
        let placed = layoutFrame(of: target).origin
        let shown = rect(of: target).origin
        let shift = CGPoint(x: placed.x - shown.x, y: placed.y - shown.y)
        target.forEachDescendant { child in
            guard child.kind == .image, let image = child.renderObject as? ImageLayer, image.owner === child, image.isSourceBacked, image.superlayer != nil,
                  let crop = arrival.crop(rect(of: child).offsetBy(dx: shift.x, dy: shift.y)) else { return }
            let poster = CALayer()
            poster.contents = snapshot
            poster.contentsGravity = .resize
            poster.contentsRect = crop
            poster.frame = image.bounds
            guard attachImagePlaceholder(poster, to: child, clip: image.sourceKey?.options ?? LoomImageOptions()) else { return }
            LoomFlightStandIns.watch(poster, image: image, until: until)
        }
    }

    public func setPresentationHosts(_ hosts: [(element: Element, host: LoomPresentationHost)]) {
        let previous = renderer.presentations
        var next: [ObjectIdentifier: LoomHostedPresentation] = [:]
        for (element, host) in hosts {
            host.owner = self
            host.element = element
            let id = ObjectIdentifier(element)
            if let current = previous[id], current.element === element, current.host === host {
                next[id] = current
            } else {
                next[id] = LoomHostedPresentation(element: element, host: host)
            }
        }
        let changed = previous.values.filter { value in
            guard let element = value.element else { return false }
            return next[ObjectIdentifier(element)] !== value
        } + next.values.filter { value in
            guard let element = value.element else { return false }
            return previous[ObjectIdentifier(element)] !== value
        }
        renderer.presentations = next
        guard !changed.isEmpty else { return }
        renderer.presentationRoutesChanged = true
        LoomLayer.geometryGeneration &+= 1
        for value in changed {
            value.element?.forEachDescendant { $0.touched = true }
            var current = value.element
            while let element = current {
                element.touched = true
                current = element.parent
            }
        }
        updateForReorder(animation: 0, curve: nil)
    }

    func syncPresentationHostFrames(animation: Double, curve: LoomCurve?) {
        for presentation in renderer.presentations.values {
            guard let element = presentation.element, let host = presentation.host, host.followsElementFrame, host.superview === self else { continue }
            let frame = frameInRoot(element)
            guard host.frame != frame else { continue }
            if animation > 0, let layer = host.layer {
                let curve = curve ?? LoomCurve(kind: .timing("easeOut"), duration: animation, delay: 0)
                LoomCurve.update(layer, properties: [.position, .bounds], curve: curve) { host.frame = frame }
            } else {
                host.frame = frame
            }
        }
    }

    public func layoutFrame(of element: Element) -> CGRect {
        frameInRoot(element)
    }

    public func unprojectedFrame(of element: Element) -> CGRect? {
        renderer.presentations[ObjectIdentifier(element)]?.originalFrame(in: renderer.root)
    }
}

public final class LoomPreviewWindow {
    private static var open: [NSWindow] = []

    @discardableResult
    public static func present(_ bytes: Data, fileName: String, dark: Bool, onEmit: ((String, [Value]) -> Void)? = nil) -> NSWindow {
        present(bytes, fileName: fileName, context: LoomUIContext(theme: dark ? .dark : .light, localize: { $0 }), prelude: nil, onEmit: onEmit)
    }

    @discardableResult
    public static func present(_ bytes: Data, fileName: String, context: LoomUIContext, prelude: String?, onEmit: ((String, [Value]) -> Void)? = nil) -> NSWindow {
        let content: NSView
        let title: String
        do {
            let doc = try LoomFile.load(bytes, fileName: fileName, prelude: prelude)
            let view = LoomView(document: doc, theme: context.theme, frame: NSRect(x: 0, y: 0, width: 440, height: 720))
            view.onEmit = { name, args in onEmit?(name, args) }
            view.onUpdate = { [weak view] _ in
                guard let view = view, let limit = view.runtime.exceeded else { return }
                view.onUpdate = nil
                DispatchQueue.main.async { [weak view] in
                    guard let window = view?.window else { return }
                    let label = NSTextField(wrappingLabelWithString: "\(fileName)\n\n\(limit)")
                    label.frame = view?.frame ?? .zero
                    label.autoresizingMask = [.width, .height]
                    window.contentView = label
                }
            }
            content = view
            title = doc.title.isEmpty ? fileName : doc.title
        } catch {
            let label = NSTextField(wrappingLabelWithString: "\(fileName)\n\n\(error)")
            label.frame = NSRect(x: 0, y: 0, width: 440, height: 200)
            content = label
            title = fileName
        }
        let window = NSWindow(contentRect: content.frame, styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
        window.title = "Loom · \(title)"
        window.isReleasedWhenClosed = false
        content.autoresizingMask = [.width, .height]
        window.contentView = content
        window.center()
        window.makeKeyAndOrderFront(nil)
        if let v = content as? LoomView { window.makeFirstResponder(v) }
        open.removeAll { !$0.isVisible }
        open.append(window)
        return window
    }
}
