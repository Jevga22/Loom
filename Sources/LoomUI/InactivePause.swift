import AppKit
import LoomCore
import LoomCoreAnimation

extension LoomView {
    var isInactiveForPause: Bool {
        guard pausesWhenInactive, let window else { return false }
        return !window.isKeyWindow
    }

    func syncInactivePause() {
        let pause = isInactiveForPause
        guard pause else {
            if inactivePaused { resetInactivePause() }
            return
        }
        if let id = inactivePauseRootId {
            inactivePaused = true
            if let root = element(id: id) { pauseRepeating(in: root) }
        } else if inactivePaused {
            pauseCreatedLayers()
        } else {
            inactivePaused = true
            renderer.collectsCreated = true
            pauseRepeatingLayers()
        }
        for layer in inactivePausedLayers.allObjects { LoomView.removeStalledAnimations(in: layer) }
    }

    private static func removeStalledAnimations(in layer: CALayer) {
        for key in layer.animationKeys() ?? [] {
            guard let a = layer.animation(forKey: key),
                  LoomInactivePausePolicy.isStalledAnimation(repeatsForever: repeatsForever(a), isRemovedOnCompletion: a.isRemovedOnCompletion, key: key) else { continue }
            layer.removeAnimation(forKey: key)
        }
        for sub in layer.sublayers ?? [] { removeStalledAnimations(in: sub) }
        if let mask = layer.mask { removeStalledAnimations(in: mask) }
    }

    func resetInactivePause() {
        inactivePaused = false
        renderer.collectsCreated = false
        renderer.createdSincePause.removeAll()
        for layer in inactivePausedLayers.allObjects { layer.resumeAnimations() }
        inactivePausedLayers.removeAllObjects()
    }

    private func pauseCreatedLayers() {
        guard !renderer.createdSincePause.isEmpty else { return }
        let created = renderer.createdSincePause
        renderer.createdSincePause.removeAll(keepingCapacity: true)
        renderer.inactivePauseMark = LoomInactivePausePolicy.nextMark(after: renderer.inactivePauseMark)
        let mark = renderer.inactivePauseMark
        for layer in created where layer.owner != nil && layer.superlayer != nil { pauseRepeating(in: layer, mark: mark) }
    }

    private func pauseRepeatingLayers() {
        var roots: [CALayer] = [content]
        if let raised = raisedView?.content { roots.append(raised) }
        if let below = belowView?.content { roots.append(below) }
        for container in mediaContainers.values {
            if let raised = container.document.raised?.content { roots.append(raised) }
        }
        for root in roots { pauseRepeating(in: root) }
    }

    private func pauseRepeating(in element: Element) {
        if let layer = element.renderObject as? CALayer {
            pauseRepeating(in: layer)
        } else {
            for child in element.children { pauseRepeating(in: child) }
        }
    }

    private func pauseRepeating(in layer: CALayer, mark: UInt32 = 0) {
        if mark != 0, let own = layer as? LoomLayer {
            if own.inactivePauseMark == mark { return }
            own.inactivePauseMark = mark
        }
        if let keys = layer.animationKeys(), !keys.isEmpty {
            if layer.speed == 0 {
                if inactivePausedLayers.contains(layer) { return }
            } else if LoomView.repeatsForever(layer, keys: keys) {
                layer.pauseAnimations()
                inactivePausedLayers.add(layer)
                return
            }
        }
        if let sublayers = layer.sublayers {
            for sub in sublayers { pauseRepeating(in: sub, mark: mark) }
        }
        if let mask = layer.mask { pauseRepeating(in: mask, mark: mark) }
    }

    static func repeatsForever(_ layer: CALayer) -> Bool {
        guard let keys = layer.animationKeys(), !keys.isEmpty else { return false }
        return repeatsForever(layer, keys: keys)
    }

    static func repeatsForever(_ layer: CALayer, keys: [String]) -> Bool {
        keys.contains { key in layer.animation(forKey: key).map { repeatsForever($0) } ?? false }
    }

    private static func repeatsForever(_ a: CAAnimation) -> Bool {
        LoomInactivePausePolicy.repeatsForever(repeatCount: a.repeatCount, repeatDuration: a.repeatDuration)
    }
}
