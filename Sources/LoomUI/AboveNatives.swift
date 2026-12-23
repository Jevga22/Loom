import AppKit
import LoomCore

final class LoomRaisedAnchor {
    weak var element: Element?
    weak var source: CALayer?
    weak var scroll: Element?
    var offset: CGPoint = .zero
    var origin: CGPoint = .zero
    var clip: CGRect = .zero
    var fade: Double = 0
    var inScroll = false
    weak var space: CALayer?
    let layer: CALayer

    init(_ e: Element, scroll: Element? = nil) {
        element = e
        self.scroll = scroll
        layer = scroll == nil ? CALayer() : LoomScrollRaisedLayer()
        layer.anchorPoint = .zero
        layer.masksToBounds = true
        layer.actions = ["bounds": NSNull(), "position": NSNull(), "sublayers": NSNull(), "cornerRadius": NSNull(), "opacity": NSNull()]
    }
}

final class LoomScrollRaisedLayer: CALayer {}

final class LoomOverMediaMark {
    static let enabled = ProcessInfo.processInfo.environment["TG_LOOM_SCROLL_MEDIA_ORDER"] != "0"
    weak var element: Element?
    var suspended = false

    init(_ e: Element) {
        element = e
    }
}

final class LoomRaisedView: NSView {
    enum Plane { case below, overMedia, above }
    let plane: Plane
    weak var owner: LoomView?
    weak var scroll: Element?
    weak var space: CALayer?
    let content = CALayer()

    init(frame frameRect: NSRect, plane: Plane = .above) {
        self.plane = plane
        super.init(frame: frameRect)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        if plane != .overMedia { layer?.masksToBounds = true }
        if plane == .below {
            autoresizingMask = [.width, .height]
            layer?.zPosition = LoomView.belowPlaneZ
        }
        content.anchorPoint = .zero
        content.actions = ["bounds": NSNull(), "position": NSNull(), "sublayers": NSNull()]
        layer?.addSublayer(content)
    }

    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }
    override var wantsUpdateLayer: Bool { true }
    override func updateLayer() {}
    override func isAccessibilityElement() -> Bool { false }
    override func accessibilityChildren() -> [Any]? { plane == .below ? nil : super.accessibilityChildren() }
    override func menu(for event: NSEvent) -> NSMenu? { plane == .below ? nil : super.menu(for: event) }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard plane != .below, let owner, !isHidden else { return nil }
        if plane == .overMedia {
            guard let scroll else { return nil }
            return owner.renderer.scrollRaisedHit(convert(point, from: superview), scroll: scroll) ? owner : nil
        }
        if let v = super.hitTest(point), v !== self { return v }
        let p = convert(point, from: superview)
        return owner.renderer.raisedHit(p, in: content) ? owner : nil
    }

    func fit(_ bounds: CGRect) {
        if frame != bounds { frame = bounds }
        let inner = CGRect(origin: .zero, size: bounds.size)
        if content.frame != inner {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            content.frame = inner
            CATransaction.commit()
        }
    }
}

extension Renderer {
    static func reaches(_ l: CALayer, _ top: CALayer) -> Bool {
        var x: CALayer? = l
        while let y = x {
            if y === top { return true }
            x = y.superlayer
        }
        return false
    }

    func routeRaised(_ e: Element, host: CALayer, offset: CGPoint, forced: Bool, visible: CGRect?, revisit: Bool, shallow: Bool = false) -> Bool {
        let id = ObjectIdentifier(e)
        let previous = raised[id] ?? lowered[id] ?? scrollRaised[id]
        if previous?.layer === host { return false }
        let target = walkingLifted ? nil : planeTarget(e, id: id)
        let existing = target?.anchor
        if let previous, previous !== existing {
            detach(e)
            previous.layer.removeFromSuperlayer()
            raised[id] = nil
            lowered[id] = nil
            scrollRaised[id] = nil
        }
        guard let target else {
            guard previous != nil else { return false }
            walk(e, host: host, offset: offset, forced: true, visible: visible, revisit: revisit)
            return true
        }
        let anchor: LoomRaisedAnchor
        if let existing {
            anchor = existing
        } else {
            if e.rendered || e.renderObject != nil { detach(e) }
            anchor = LoomRaisedAnchor(e, scroll: target.scroll)
            switch target.plane {
            case .above: raised[id] = anchor
            case .below: lowered[id] = anchor
            case .overMedia: scrollRaised[id] = anchor
            }
        }
        if anchor.layer.superlayer !== target.host { target.host.addSublayer(anchor.layer) }
        anchor.inScroll = target.space != nil
        anchor.space = target.space
        anchor.source = host
        anchor.offset = offset
        anchor.fade = Renderer.ownFade(e)?.duration ?? 0
        if target.plane != .overMedia { placeRaised(anchor) }
        else if existing == nil { placeScrollRaised(anchor, animation: 0) }
        walk(e, host: anchor.layer, offset: .zero, forced: forced || existing == nil, visible: nil, revisit: revisit, shallow: shallow && existing != nil)
        return true
    }

    private struct PlaneTarget {
        let plane: LoomRaisedView.Plane
        let host: CALayer
        let anchor: LoomRaisedAnchor?
        var space: CALayer?
        var scroll: Element?
    }

    private func planeTarget(_ e: Element, id: ObjectIdentifier) -> PlaneTarget? {
        if e.style.aboveNatives {
            let anchor = raised[id]
            guard let (host, space) = raisedTarget(e, anchor) else { return nil }
            return PlaneTarget(plane: .above, host: host, anchor: anchor, space: space)
        }
        if e.style.belowNatives, let host = loweredTarget(e, lowered[id]) {
            return PlaneTarget(plane: .below, host: host, anchor: lowered[id])
        }
        guard let mark = overMedia[id], mark.element === e else { return nil }
        mark.suspended = !Renderer.staysOverMedia(e)
        guard !mark.suspended, let scroll = Renderer.raisingScroll(e) else { return nil }
        let anchor = scrollRaised[id].flatMap { $0.scroll === scroll ? $0 : nil }
        guard let host = anchor?.layer.superlayer ?? scrollRaisedHost?(scroll) else { return nil }
        return PlaneTarget(plane: .overMedia, host: host, anchor: anchor, scroll: scroll)
    }

    private func loweredTarget(_ e: Element, _ existing: LoomRaisedAnchor?) -> CALayer? {
        var p = e.parent
        while let x = p {
            if Renderer.liftStops(x) || x.style.aboveNatives || x.style.belowNatives { return nil }
            p = x.parent
        }
        return existing?.layer.superlayer ?? loweredHost?()
    }

    private func raisedTarget(_ e: Element, _ existing: LoomRaisedAnchor?) -> (CALayer, CALayer?)? {
        var scroll: Element?
        var inList = false
        var horizontal = false
        var p = e.parent
        while let x = p {
            if x.kind == .list {
                guard !inList, scroll == nil, raisedScrollHost != nil, liftsOverMedia, followsMedia else { return nil }
                inList = true
            } else if e.style.aboveNativesInScroll, x.kind == .hlist || (x.kind == .hscroll && !x.style.pager) {
                guard scroll == nil, !inList else { return nil }
                horizontal = true
            } else if x.kind.isScroll || x.kind == .hlist {
                guard scroll == nil, !horizontal, x.kind == .scroll else { return nil }
                scroll = x
            }
            p = x.parent
        }
        guard let x = scroll else {
            guard !inList, existing?.inScroll != true, let top = existing?.layer.superlayer ?? raisedHost?() else { return nil }
            return (top, nil)
        }
        guard let host = raisedScrollHost, let s = x.renderObject as? ScrollLayer, !s.horizontal else { return nil }
        if let a = existing, a.inScroll, a.space === s.content, let top = a.layer.superlayer { return (top, s.content) }
        guard let top = host(x) else { return nil }
        return (top, s.content)
    }

    static func raisingScroll(_ e: Element) -> Element? {
        var p = e.parent
        var found: Element?
        while let x = p {
            if found == nil {
                if x.kind == .hscroll || x.kind == .hlist { return nil }
                if x.kind == .scroll {
                    guard let s = x.renderObject as? ScrollLayer, !s.horizontal, !x.style.aboveNatives else { return nil }
                    found = x
                }
            } else if x.style.aboveNatives {
                return nil
            }
            p = x.parent
        }
        return found
    }

    static func liftStops(_ parent: Element) -> Bool {
        parent.isLazy || parent.kind.isScroll || parent.kind == .list || parent.kind == .hlist
    }

    static func keepsLiftedContent(_ s: ElementStyle) -> Bool {
        s.pressScale == 1 && s.opacity >= 1 && s.scale == 1 && s.scaleX == 1 && s.scaleY == 1 && s.rotation == 0
            && s.transform == .null && s.rotation3D == .null && s.cube == .null
    }

    static func outermostLiftBlocker(_ media: Element) -> Element? {
        var found: Element?
        var current = media
        while let parent = current.parent, !liftStops(parent) {
            if !keepsLiftedContent(parent.style) { found = parent }
            current = parent
        }
        return found
    }

    static func staysOverMedia(_ e: Element) -> Bool {
        var current = e
        while let parent = current.parent, !liftStops(parent) {
            if !keepsLiftedContent(parent.style) { return false }
            var after = false
            for s in parent.children {
                if after, !s.style.hidden, containsMedia(s) { return false }
                if s === current { after = true }
            }
            current = parent
        }
        return true
    }

    static func containsMedia(_ e: Element) -> Bool {
        if e.kind == .media { return true }
        for c in e.children where containsMedia(c) { return true }
        return false
    }

    private func unmarkOverMedia(_ s: Element) {
        if s.kind.isTransparent, !s.isLazy {
            for c in s.children { unmarkOverMedia(c) }
            return
        }
        let id = ObjectIdentifier(s)
        guard overMedia[id]?.element === s else { return }
        overMedia[id] = nil
        s.touched = true
    }

    func markOverMedia(_ media: Element) {
        var rect = media.frame.offsetBy(dx: media.style.offsetX, dy: media.style.offsetY)
        var current = media
        var inScroll: Bool?
        var blocker = Renderer.outermostLiftBlocker(media)
        while let parent = current.parent, !Renderer.liftStops(parent) {
            let siblings = parent.children
            if siblings.count > 1, parent.kind != .fits, siblings.last !== current, let index = siblings.firstIndex(where: { $0 === current }) {
                var start = index + 1
                if blocker == nil {
                    for i in stride(from: siblings.count - 1, to: index, by: -1) where !siblings[i].style.hidden && Renderer.containsMedia(siblings[i]) {
                        start = i + 1
                        break
                    }
                }
                let kept = blocker == nil ? start : siblings.count
                if !overMedia.isEmpty, kept > index + 1 {
                    for s in siblings[(index + 1)..<kept] { unmarkOverMedia(s) }
                }
                if blocker == nil {
                    for s in siblings[start...] where !markLifted(s, over: rect, media: media, inScroll: &inScroll) { return }
                }
            }
            if !parent.kind.isTransparent {
                rect = rect.offsetBy(dx: parent.frame.minX + parent.style.offsetX, dy: parent.frame.minY + parent.style.offsetY)
            }
            if parent === blocker { blocker = nil }
            current = parent
        }
        if overMedia.count >= overMediaPrune {
            overMedia = overMedia.filter { $0.value.element != nil }
            overMediaPrune = max(256, overMedia.count * 2)
        }
    }

    private func markLifted(_ s: Element, over rect: CGRect, media: Element, inScroll: inout Bool?) -> Bool {
        let style = s.style
        guard !style.hidden, s.kind != .spacer else { return true }
        if s.kind.isTransparent, !s.isLazy {
            for c in s.children where !markLifted(c, over: rect, media: media, inScroll: &inScroll) { return false }
            return true
        }
        let frame = s.frame.offsetBy(dx: style.offsetX, dy: style.offsetY)
        guard frame.width > 0, frame.height > 0, frame.intersects(rect) else { return true }
        let id = ObjectIdentifier(s)
        if overMedia[id]?.element === s { return true }
        if inScroll == nil { inScroll = Renderer.raisingScroll(media) != nil }
        guard inScroll == true else { return false }
        overMedia[id] = LoomOverMediaMark(s)
        s.touched = true
        return true
    }

    static func raisedScrollBounds(_ content: CALayer) -> CGRect {
        guard let viewport = content.superlayer else { return content.bounds }
        return LoomMediaScrollGeometry.raisedBounds(documentBounds: content.bounds, containerBounds: viewport.bounds)
    }

    private static func frame(of element: Element, in space: CALayer) -> CGRect? {
        guard let layer = element.renderObject as? CALayer, reaches(layer, space) else { return nil }
        return layer.convert(layer.bounds, to: space)
    }

    @discardableResult
    func placeScrollRaised(_ a: LoomRaisedAnchor, animation: Double) -> Bool {
        guard let e = a.element, let scroll = a.scroll, let space = (scroll.renderObject as? ScrollLayer)?.content,
              let source = a.source, Renderer.reaches(source, space), a.layer.superlayer != nil else { return false }
        let placement = LoomRaisedPlacement(of: e, at: space.convert(a.offset, from: source), area: Renderer.raisedScrollBounds(space),
                                            limit: nil, inScroll: true, until: scroll) { Renderer.frame(of: $0, in: space) }
        a.origin = placement.origin
        a.clip = placement.visible
        let bounds = placement.bounds, position = placement.clip.origin
        let l = a.layer
        if l.bounds != bounds { l.bounds = bounds }
        if l.cornerRadius != placement.cornerRadius { l.cornerRadius = placement.cornerRadius }
        if l.position != position {
            let from = l.presentation()?.position ?? l.position
            l.position = position
            if animation > 0 {
                let move = CABasicAnimation(keyPath: "position")
                move.fromValue = NSValue(point: from)
                move.toValue = NSValue(point: position)
                move.duration = animation
                move.timingFunction = CAMediaTimingFunction(name: .easeOut)
                l.add(move, forKey: "position")
            }
        }
        return true
    }

    func syncScrollRaised(animation: Double) {
        guard !scrollRaised.isEmpty else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        for (id, a) in scrollRaised {
            if let e = a.element, e.rendered, placeScrollRaised(a, animation: animation) { continue }
            scrollRaised[id] = nil
            Renderer.dropRaised(a.layer, animation: animation, fade: a.fade)
        }
        CATransaction.commit()
    }

    func scrollRaisedHit(_ p: CGPoint, scroll: Element) -> Bool {
        for a in scrollRaised.values where a.scroll === scroll {
            guard let e = a.element, e.rendered, a.clip.contains(p) else { continue }
            if LoomView.paintedHit(e, CGPoint(x: p.x - a.origin.x, y: p.y - a.origin.y)) { return true }
        }
        return false
    }

    func scrollRaisedFrame(_ l: CALayer, frame: CGRect) -> CGRect? {
        var x: CALayer? = l
        while let y = x {
            if y === root { return nil }
            if y is LoomScrollRaisedLayer, let a = scrollRaised.values.first(where: { $0.layer === y }) {
                guard let space = (a.scroll?.renderObject as? ScrollLayer)?.content else { return nil }
                let r = l.convert(frame, to: a.layer).offsetBy(dx: a.origin.x, dy: a.origin.y)
                return space.convert(r, to: root)
            }
            x = y.superlayer
        }
        return nil
    }

    @discardableResult
    func placeRaised(_ a: LoomRaisedAnchor) -> Bool {
        var open = true
        return placeRaised(a, transaction: &open)
    }

    func placeRaised(_ a: LoomRaisedAnchor, transaction open: inout Bool) -> Bool {
        guard let e = a.element, let source = a.source else { return false }
        let space: CALayer
        if a.inScroll {
            guard let s = a.space else { return false }
            space = s
        } else {
            space = root
        }
        guard Renderer.reaches(source, space) else { return false }
        let area = a.inScroll ? Renderer.raisedScrollBounds(space) : space.bounds
        let placement = LoomRaisedPlacement(of: e, at: space.convert(a.offset, from: source), area: area,
                                            limit: space.bounds, inScroll: a.inScroll) { Renderer.frame(of: $0, in: space) }
        a.origin = placement.origin
        a.clip = placement.visible
        let bounds = placement.bounds, position = placement.clip.origin, radius = placement.cornerRadius, maskFrame = placement.maskFrame
        let l = a.layer
        let masks = placement.clipped || a.inScroll || raisedClipsToRoot
        if l.masksToBounds != masks {
            openPlacement(&open)
            l.masksToBounds = masks
        }
        guard l.bounds != bounds || l.position != position || l.cornerRadius != radius || l.mask?.frame != maskFrame else { return true }
        openPlacement(&open)
        if l.bounds != bounds { l.bounds = bounds }
        if l.position != position { l.position = position }
        if l.cornerRadius != radius { l.cornerRadius = radius }
        if let maskFrame {
            let mask = l.mask ?? CALayer()
            if l.mask == nil {
                mask.backgroundColor = CGColor(gray: 0, alpha: 1)
                l.mask = mask
            }
            mask.frame = maskFrame
        } else if l.mask != nil {
            l.mask = nil
        }
        return true
    }

    func openPlacement(_ open: inout Bool) {
        guard !open else { return }
        open = true
        placements += 1
        CATransaction.begin()
        CATransaction.setDisableActions(true)
    }

    func syncRaised(animation: Double, below: Bool = false) {
        var open = false
        for (id, a) in below ? lowered : raised {
            if let e = a.element, e.rendered, placeRaised(a, transaction: &open) { continue }
            openPlacement(&open)
            if below { lowered[id] = nil } else { raised[id] = nil }
            Renderer.dropRaised(a.layer, animation: animation, fade: a.fade)
        }
        if open { CATransaction.commit() }
    }

    static func dropRaised(_ l: CALayer, animation: Double, fade: Double) {
        let retiring = max(fade, (l.sublayers ?? []).compactMap { $0.animation(forKey: "retire")?.duration }.max() ?? 0)
        if retiring > 0 {
            DispatchQueue.main.asyncAfter(deadline: .now() + retiring + 0.02) { l.removeFromSuperlayer() }
            return
        }
        guard animation > 0, l.sublayers?.isEmpty == false else {
            l.removeFromSuperlayer()
            return
        }
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = l.presentation()?.opacity ?? l.opacity
        fade.toValue = 0
        fade.duration = animation
        CATransaction.begin()
        CATransaction.setCompletionBlock { l.removeFromSuperlayer() }
        l.opacity = 0
        l.add(fade, forKey: "retire")
        CATransaction.commit()
    }

    func raisedFrame(_ l: CALayer, frame: CGRect) -> CGRect? {
        var x: CALayer? = l
        while let y = x {
            if y === root { return nil }
            for a in raised.values where a.layer === y {
                let r = l.convert(frame, to: a.layer).offsetBy(dx: a.origin.x, dy: a.origin.y)
                guard a.inScroll else { return r }
                return a.space?.convert(r, to: root)
            }
            for a in lowered.values where a.layer === y {
                return l.convert(frame, to: a.layer).offsetBy(dx: a.origin.x, dy: a.origin.y)
            }
            x = y.superlayer
        }
        return nil
    }

    func raisedHit(_ p: CGPoint, in top: CALayer) -> Bool {
        for a in raised.values where a.layer.superlayer === top {
            guard let e = a.element, e.rendered, a.clip.contains(p) else { continue }
            if LoomView.paintedHit(e, CGPoint(x: p.x - a.origin.x, y: p.y - a.origin.y)) { return true }
        }
        return false
    }
}

extension LoomView {
    static let belowPlaneZ: CGFloat = -1000

    func raisedLayerHost(forLift: Bool = false, below: Bool = false) -> LoomRaisedView {
        if !forLift, let view = below ? belowView : raisedView { return view }
        let v = LoomRaisedView(frame: bounds, plane: below ? .below : .above)
        if forLift { return v }
        v.owner = self
        v.fit(bounds)
        if below {
            belowView = v
            addSubview(v, positioned: .below, relativeTo: nil)
        } else {
            raisedView = v
            addSubview(v)
        }
        return v
    }

    func syncRaisedView(animation: Double, below: Bool = false) {
        renderer.syncRaised(animation: animation, below: below)
        if !below, !scrollRaisedViews.isEmpty { pruneScrollRaisedViews(retry: true) }
        guard let view = below ? belowView : raisedView else { return }
        if prunePlane(below: below, delay: animation) { return }
        view.fit(bounds)
        if !below { raiseAboveNatives() }
    }

    @discardableResult
    private func prunePlane(below: Bool, delay: Double, tries: Int = 20) -> Bool {
        guard let view = below ? belowView : raisedView, below ? renderer.lowered.isEmpty : renderer.raised.isEmpty else { return false }
        if view.subviews.isEmpty, view.content.sublayers?.isEmpty != false {
            view.removeFromSuperview()
            if below { belowView = nil } else { raisedView = nil }
            return true
        }
        if tries > 0 {
            DispatchQueue.main.asyncAfter(deadline: .now() + delay + 0.05) { [weak self] in
                self?.prunePlane(below: below, delay: 0.1, tries: tries - 1)
            }
        }
        return false
    }

    func raiseAboveNatives() {
        guard let v = raisedView, v.superview === self else { return }
        let lift = reorder?.lift?.host ?? dropShield.flatMap { $0.superview === self ? $0 : nil }
        if let lift {
            guard let i = subviews.firstIndex(of: v), let j = subviews.firstIndex(of: lift), i != j - 1 else { return }
            addSubview(v, positioned: .below, relativeTo: lift)
        } else if subviews.last !== v {
            addSubview(v, positioned: .above, relativeTo: nil)
        }
    }

    func raisedParent(for e: Element) -> NSView? {
        guard !renderer.raised.isEmpty, raisedView != nil || !scrollRaisedViews.isEmpty else { return nil }
        var p: Element? = e
        while let x = p {
            if x.style.aboveNatives, let a = renderer.raised[ObjectIdentifier(x)] {
                if let v = raisedView, scrollRaisedViews.isEmpty { return v }
                let top = a.layer.superlayer
                if let v = raisedView, top === v.content { return v }
                return scrollRaisedViews.values.first { top === $0.content }
            }
            p = x.parent
        }
        return nil
    }

    func raisedScrollLayerHost(for x: Element) -> CALayer? {
        guard mediaFollowsScroll || hostedViewsFollowScroll, x.kind == .scroll, let s = x.renderObject as? ScrollLayer, !s.horizontal else { return nil }
        let id = ObjectIdentifier(x)
        if let v = scrollRaisedViews[id], v.superview != nil, v.space === s.content { return v.content }
        let container = mediaContainer(scroll: x, layer: s)
        placeScrollContainer(container, scroll: x, layer: s)
        scrollRaisedViews[id]?.removeFromSuperview()
        let v = LoomRaisedView(frame: container.raisedBounds)
        v.owner = self
        v.scroll = x
        v.space = s.content
        v.fit(container.raisedBounds)
        container.document.addSubview(v)
        scrollRaisedViews[id] = v
        return v.content
    }

    private func placeScrollContainer(_ c: LoomMediaScrollContainer, scroll x: Element, layer s: ScrollLayer) {
        if s.mirrorDocument !== c.document { s.mirrorDocument = c.document }
        c.place(frame: renderer.layerFrame(x, in: renderer.root) ?? .zero, content: s.content)
    }

    func placeScrollRaisedViews(_ placed: inout Set<ObjectIdentifier>) {
        for (id, v) in scrollRaisedViews {
            guard let c = mediaContainers[id], v.superview === c.document else { continue }
            if !placed.contains(id), let x = v.scroll, let s = x.renderObject as? ScrollLayer, s.superlayer != nil, s.content === v.space {
                placed.insert(id)
                placeScrollContainer(c, scroll: x, layer: s)
            }
            v.fit(c.raisedBounds)
            if c.document.subviews.last !== v { c.document.addSubview(v, positioned: .above, relativeTo: nil) }
            if c.superview === self { keepAboveNatives(c) }
        }
    }

    private func keepAboveNatives(_ c: NSView) {
        let ceiling = raisedView.flatMap { $0.superview === self ? $0 : nil } ?? reorder?.lift?.host
        if let ceiling {
            guard let i = subviews.firstIndex(of: c), let j = subviews.firstIndex(of: ceiling), i != j - 1 else { return }
            addSubview(c, positioned: .below, relativeTo: ceiling)
        } else if subviews.last !== c {
            addSubview(c, positioned: .above, relativeTo: nil)
        }
    }

    func pruneScrollRaisedViews(retry: Bool) {
        var waiting = false
        for (id, v) in scrollRaisedViews {
            guard !renderer.raised.values.contains(where: { $0.layer.superlayer === v.content }) else { continue }
            guard v.subviews.isEmpty, (v.content.sublayers ?? []).isEmpty else {
                waiting = true
                continue
            }
            v.removeFromSuperview()
            scrollRaisedViews[id] = nil
        }
        guard waiting, retry else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
            self?.pruneScrollRaisedViews(retry: false)
        }
    }
}
