import AppKit
import LoomCore

struct LoomRevealCurve {
    static let far = LoomRevealCurve(x1: 0.5, y1: 1.0 + 0.4 / 3.0, x2: 1.0, y2: 1.0)
    let x1: CGFloat, y1: CGFloat, x2: CGFloat, y2: CGFloat

    func progress(_ t: CGFloat) -> CGFloat {
        CGFloat(LoomRevealCurveMath(x1: Double(x1), y1: Double(y1), x2: Double(x2), y2: Double(y2)).progress(Double(t)))
    }

    var timingFunction: CAMediaTimingFunction {
        CAMediaTimingFunction(controlPoints: Float(x1), Float(y1), Float(x2), Float(y2))
    }
}

struct LoomMinimalRevealAlignment {
    typealias Edge = LoomRevealEdge

    let row: Element
    let scroll: Element
    let edge: Edge
    let previous: Element?
    let presentedOffset: CGFloat?

    func animationStart() -> (offset: CGFloat, near: Bool)? {
        LoomMinimalRevealMath.animationStart(
            presentedOffset: presentedOffset,
            target: scroll.scrollOffset.y,
            viewportHeight: scroll.frame.height,
            maxScrollOffset: scroll.maxScrollOffset
        )
    }

    func target(in view: LoomView) -> (offset: CGFloat, canAnimate: Bool) {
        let frame = view.absoluteFrame(row)
        let viewport = view.absoluteFrame(scroll)
        return LoomMinimalRevealMath.targetOffset(
            rowMinY: frame.minY,
            rowHeight: frame.height,
            viewportMinY: viewport.minY,
            viewportHeight: viewport.height,
            scrollOffsetY: scroll.scrollOffset.y,
            contentSizeHeight: scroll.contentSize.height,
            insetTop: scroll.contentInsetTop,
            insetBottom: scroll.contentInsetBottom,
            maxScrollOffset: scroll.maxScrollOffset,
            edge: edge,
            previousHeight: previous?.frame.height ?? 0
        )
    }
}

extension ScrollLayer {
    func cancelReveal(keepMotion: Bool = false) {
        guard revealFrom != nil else { return }
        revealFrom = nil
        minimalRevealActive = false
        pendingRevealFlash?.removeFromSuperlayer()
        pendingRevealFlash = nil
        if !keepMotion {
            for key in content.animationKeys() ?? [] where key.hasPrefix(LoomView.revealKey) {
                content.removeAnimation(forKey: key)
                mirror?.removeAnimation(forKey: key)
                followHub?.note(self)
            }
            for sub in content.sublayers ?? [] where sub.zPosition == 1 {
                for key in sub.animationKeys() ?? [] where key.hasPrefix(ScrollLayer.pinPrefix + LoomView.revealKey) { sub.removeAnimation(forKey: key) }
            }
        }
        lastOffset = CGPoint(x: -1, y: -1)
    }
}

extension LoomView {
    static let revealKey = "reveal"
    static var revealSerial = 0
    static let revealFlashName = "loom.reveal.flash"
    static let revealDuration: Double = 0.35

    static func revealSpring(_ keyPath: String) -> CASpringAnimation {
        let a = CASpringAnimation(keyPath: keyPath)
        a.mass = 3
        a.stiffness = 1000
        a.damping = 500
        a.initialVelocity = 0
        a.duration = 0.5
        a.timingFunction = CAMediaTimingFunction(name: .linear)
        return a
    }

    public func pulseFocus(id: String, since: CFTimeInterval) {
        if hasPendingUpdate { updateNow() }
        guard let layer = element(id: id)?.renderObject as? LoomLayer else { return }
        let animation = LoomView.revealSpring("opacity")
        animation.fromValue = layer.presentation()?.opacity ?? layer.opacity
        animation.toValue = 0.5
        animation.autoreverses = true
        animation.beginTime = layer.convertTime(since, from: nil)
        layer.add(animation, forKey: LoomView.revealFlashName)
    }

    public func contentOffset(of id: String, in scroll: Element) -> CGFloat? {
        func find(_ e: Element) -> Element? {
            for c in e.children {
                if c.style.id == id { return c }
                if let d = find(c) { return d }
            }
            return nil
        }
        updateNow()
        if find(scroll) == nil, runtime.realizeRow(withId: id) != nil { updateNow() }
        guard let row = find(scroll), !row.style.hidden else { return nil }
        return absoluteFrame(row).minY - absoluteFrame(scroll).minY + scroll.scrollOffset.y
    }

    @discardableResult
    public func reveal(id: String, animated: Bool = true, flash: Bool = true) -> Bool {
        cancelPendingMinimalReveal()
        updateNow()
        if element(id: id) == nil, runtime.realizeRow(withId: id) != nil { updateNow() }
        guard let row = element(id: id), !row.style.hidden else { return false }
        guard let scroll = LoomRevealFlashGeometry.scrollAncestor(row) else {
            if flash { flashRow(row, in: nil, delay: 0) }
            return true
        }
        let layer = scroll.renderObject as? ScrollLayer
        layer?.cancelReveal(keepMotion: true)
        let frame = LoomRevealFlashGeometry.revealRowFrame(row, absoluteFrame: absoluteFrame)
        let rowY = frame.minY - absoluteFrame(scroll).minY + scroll.scrollOffset.y
        let geometry = LoomRevealGeometry(viewport: scroll.frame.height, insetTop: scroll.contentInsetTop, insetBottom: scroll.contentInsetBottom, contentHeight: scroll.contentSize.height, scale: window?.loomRasterScale ?? 2)
        guard let target = geometry.centeredOffset(rowY: rowY, rowHeight: frame.height), target != scroll.scrollOffset.y else {
            if flash { flashRow(row, in: scroll, delay: 0) }
            return true
        }
        guard animated, let layer else {
            self.scroll(scroll, toOffset: target, animated: false)
            if flash { flashRow(row, in: scroll, delay: 0) }
            return true
        }
        let current = scroll.scrollOffset.y + layer.residualOffsetY()
        let viewport = scroll.frame.height
        let near = abs(current - target) <= viewport
        let from = near ? current : min(max(0, current < target ? target - viewport : target + viewport), scroll.maxScrollOffset)
        if !near { layer.dropResiduals() }
        let p0 = near ? layer.content.position.y : -from
        layer.revealFrom = CGPoint(x: scroll.scrollOffset.x, y: from)
        layer.revealTarget = target
        releaseHeldPositionForNavigation(scroll)
        navigateScroll(scroll, by: target - scroll.scrollOffset.y)
        guard scroll.scrollOffset.y == target else {
            layer.cancelReveal(keepMotion: true)
            installScrollFlight(layer, bottom: false, target: scroll.scrollOffset.y, from: p0, to: -target,
                                duration: LoomView.revealDuration, timing: LoomView.scrollTiming)
            if flash { flashRow(row, in: scroll, delay: 0) }
            return true
        }
        animateReveal(row, in: scroll, layer: layer, target: target, fromPosition: p0, near: near, flash: flash)
        return true
    }

    func anchorDuringScale(_ row: Element, at center: CGFloat) {
        guard let scroll = LoomRevealFlashGeometry.scrollAncestor(row) else { return }
        let frame = absoluteFrame(row)
        let viewport = absoluteFrame(scroll)
        let top = viewport.minY + scroll.contentInsetTop + frame.height / 2
        let bottom = viewport.maxY - scroll.contentInsetBottom - frame.height / 2
        let offset = scroll.scrollOffset.y + frame.midY - min(max(top, center), bottom)
        let scale = renderer.scale
        scroll.scrollOffset.y = min(max(0, (offset * scale).rounded() / scale), scroll.maxScrollOffset)
    }

    private func revealMinimally(id: String, edge: LoomMinimalRevealAlignment.Edge, previous: String?) {
        updateForMinimalReveal()
        guard let row = element(id: id), !row.style.hidden, let scroll = LoomRevealFlashGeometry.scrollAncestor(row) else { return }
        let frame = absoluteFrame(row)
        let viewport = absoluteFrame(scroll)
        let rowY = frame.minY - viewport.minY + scroll.scrollOffset.y - scroll.contentInsetTop
        let roundedBottom = rowY.rounded() + frame.height + scroll.contentInsetTop - scroll.scrollOffset.y
        if frame.minY >= viewport.minY, frame.maxY <= viewport.maxY,
           scroll.contentInsetBottom == 0 || roundedBottom <= viewport.height - scroll.contentInsetBottom { return }

        if let previous, element(id: previous) == nil, runtime.realizeRow(withId: previous) != nil { updateNow() }
        let previousRow = previous.flatMap { element(id: $0) }
        let layer = scroll.renderObject as? ScrollLayer
        let startPosition = layer?.content.position.y ?? 0
        let presented = layer.map { scroll.scrollOffset.y + $0.residualOffsetY() }
        let alignment = LoomMinimalRevealAlignment(row: row, scroll: scroll, edge: edge, previous: previousRow, presentedOffset: presented)
        let target = alignment.target(in: self).offset
        guard target != scroll.scrollOffset.y else { return }

        layer?.cancelReveal(keepMotion: true)
        releaseHeldPositionForNavigation(scroll)
        navigateScroll(scroll, by: target - scroll.scrollOffset.y, aligning: alignment)
        guard let layer, layer.minimalRevealActive, let start = alignment.animationStart() else { return }
        let settledTarget = scroll.scrollOffset.y
        animateReveal(row, in: scroll, layer: layer, target: settledTarget, fromPosition: start.near ? startPosition : -start.offset, near: start.near, flash: false)
    }

    private func animateReveal(_ row: Element, in scroll: Element, layer: ScrollLayer, target: CGFloat, fromPosition p0: CGFloat, near: Bool, flash: Bool) {
        let animation: CABasicAnimation
        if near {
            animation = LoomView.revealSpring("position")
            animation.speed = Float(animation.duration / LoomView.revealDuration)
        } else {
            animation = CABasicAnimation(keyPath: "position")
            animation.duration = LoomView.revealDuration
            animation.timingFunction = LoomRevealCurve.far.timingFunction
        }
        let s = max(1, layer.contentsScale)
        animation.fromValue = NSValue(point: CGPoint(x: 0, y: (p0 * s).rounded() / s - (-target * s).rounded() / s))
        animation.toValue = NSValue(point: .zero)
        animation.isAdditive = true
        animation.isRemovedOnCompletion = true
        animation.delegate = LoomAnimationCompletion { [weak self, weak layer, weak scroll] _ in
            guard let self, let layer, let scroll, layer.revealFrom != nil, !(layer.content.animationKeys() ?? []).contains(where: { $0.hasPrefix(LoomView.revealKey) }) else { return }
            layer.pendingRevealFlash = nil
            layer.cancelReveal()
            self.applyScroll(scroll)
        }
        LoomView.revealSerial &+= 1
        layer.installNavigation(animation, bottom: false, target: scroll.scrollOffset.y, key: LoomView.revealKey + String(LoomView.revealSerial))
        if flash {
            let pending = flashRow(row, in: scroll, delay: near ? 0 : LoomView.revealDuration)
            if !near { layer.pendingRevealFlash = pending }
        }
    }

    public func revealWhenReady(id: String, flash: Bool = true) {
        pendingReveal = LoomPendingReveal(id: id, mode: .centered(flash: flash))
        schedulePendingReveal()
    }

    public func revealMinimalWhenReady(id: String, edge: String, previous: String? = nil) {
        revealMinimalWhenReady(id: id, edge: edge, previous: previous, placementCompletion: nil)
    }

    public func revealMinimalWhenReady(id: String, edge: String, previous: String? = nil, placementCompletion: (() -> Void)?) {
        cancelPendingMinimalReveal()
        guard let edge = LoomMinimalRevealAlignment.Edge(rawValue: edge) else {
            placementCompletion?()
            return
        }
        pendingReveal = LoomPendingReveal(id: id, mode: .minimal(edge: edge, previous: previous), placementCompletion: placementCompletion)
        schedulePendingReveal()
    }

    func cancelPendingMinimalReveal() {
        if case .minimal? = pendingReveal?.mode { pendingReveal = nil }
    }

    func recheckPendingMinimalReveal() {
        guard let pending = pendingReveal, case .minimal = pending.mode else { return }
        guard element(id: pending.id) != nil || runtime.realizeRow(withId: pending.id) != nil else {
            pendingReveal = nil
            return
        }
        pending.waitingForLazyRows = false
    }

    func schedulePendingReveal() {
        guard !pendingRevealScheduled, let pending = pendingReveal else { return }
        switch pending.mode {
        case .centered:
            guard element(id: pending.id) != nil else { return }
        case .minimal:
            guard !pending.waitingForLazyRows || element(id: pending.id) != nil else { return }
        }
        pendingRevealScheduled = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            let wasPlacing = self.isPlacingMinimalReveal
            defer { self.isPlacingMinimalReveal = wasPlacing }
            if self.pendingReveal === pending, case .minimal = pending.mode {
                self.isPlacingMinimalReveal = true
                self.updateForMinimalReveal()
            }
            self.pendingRevealScheduled = false
            guard let current = self.pendingReveal, current.id == pending.id, current.mode == pending.mode else {
                self.schedulePendingReveal()
                return
            }
            switch current.mode {
            case let .centered(flash):
                self.pendingReveal = nil
                if !self.reveal(id: current.id, flash: flash), self.pendingReveal == nil { self.pendingReveal = current }
            case let .minimal(edge, previous):
                guard current === pending else { self.schedulePendingReveal(); return }
                guard self.element(id: current.id) != nil || (!current.waitingForLazyRows && self.runtime.realizeRow(withId: current.id) != nil) else {
                    current.waitingForLazyRows = true
                    return
                }
                let placementCompletion = current.takePlacementCompletion()
                self.pendingReveal = nil
                self.revealMinimally(id: current.id, edge: edge, previous: previous)
                placementCompletion?()
            }
        }
    }

    @discardableResult
    private func flashRow(_ row: Element, in scroll: Element?, delay: Double) -> CALayer {
        let (host, frame) = LoomRevealFlashGeometry.placement(
            row: row, scroll: scroll, boundsWidth: bounds.width, content: content, absoluteFrame: absoluteFrame,
            cardHost: { element -> CALayer? in
                guard let layer = element.renderObject as? LoomLayer, !(layer is FlatLayer) else { return nil }
                return layer
            },
            scrollHost: { ($0.renderObject as? ScrollLayer)?.content }
        )
        let flash = CALayer()
        flash.actions = ["position": NSNull(), "bounds": NSNull(), "opacity": NSNull(), "backgroundColor": NSNull()]
        flash.frame = frame
        flash.backgroundColor = theme.colorOrNil(.token("focus")) ?? theme.color(nil, default: "accent").copy(alpha: 0.4)
        flash.opacity = 0
        flash.zPosition = 999
        flash.name = LoomView.revealFlashName
        (host as? LoomLayer)?.revealFlash = flash
        host.addSublayer(flash)
        let animation = LoomView.revealSpring("opacity")
        animation.fromValue = 0
        animation.toValue = 0.5
        animation.autoreverses = true
        animation.isRemovedOnCompletion = true
        animation.fillMode = .forwards
        if delay > 0 {
            animation.beginTime = flash.convertTime(CACurrentMediaTime(), from: nil) + delay
            animation.fillMode = .both
        }
        animation.delegate = LoomAnimationCompletion { [weak flash] _ in flash?.removeFromSuperlayer() }
        flash.add(animation, forKey: "opacity")
        return flash
    }
}
