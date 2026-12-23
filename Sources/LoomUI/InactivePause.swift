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
        for layer in inactivePausedLayers.allObjects { layer.removeStalledAnimations() }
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
        var roots: [LoomHostLayer] = [content]
        if let raised = raisedView?.content { roots.append(raised) }
        if let below = belowView?.content { roots.append(below) }
        for container in mediaContainers.values {
            if let raised = container.document.raised?.content { roots.append(raised) }
        }
        for root in roots { pauseRepeating(in: root) }
    }

    private func pauseRepeating(in element: Element) {
        if let layer = element.appKitLayer {
            pauseRepeating(in: layer)
        } else {
            for child in element.children { pauseRepeating(in: child) }
        }
    }

    private func pauseRepeating(in layer: LoomHostLayer, mark: UInt32 = 0) {
        layer.appKitLayer?.pauseRepeatingAnimations(visit: { candidate in
            if mark != 0, let own = candidate as? LoomLayer {
                if own.inactivePauseMark == mark { return false }
                own.inactivePauseMark = mark
            }
            return true
        }, alreadyPaused: { candidate in
            self.inactivePausedLayers.contains(candidate)
        }, didPause: { candidate in
            self.inactivePausedLayers.add(candidate)
        })
    }

    static func repeatsForever(_ layer: LoomHostLayer) -> Bool {
        layer.appKitLayer?.loomRepeatsForever() ?? false
    }

    static func repeatsForever(_ layer: LoomHostLayer, keys: [String]) -> Bool {
        layer.appKitLayer?.loomRepeatsForever(keys: keys) ?? false
    }
}
