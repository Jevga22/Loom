import LoomCore
import LoomCoreAnimation

struct LoomPausableAnimation {
    let repeatsForever: Bool
    let isRemovedOnCompletion: Bool
}

extension LoomPausableAnimation {
    init(repeatCount: Float, repeatDuration: Double, isRemovedOnCompletion: Bool) {
        self.init(
            repeatsForever: LoomInactivePausePolicy.repeatsForever(repeatCount: repeatCount, repeatDuration: repeatDuration),
            isRemovedOnCompletion: isRemovedOnCompletion
        )
    }
}

protocol LoomPausableLayer: LoomAnimatedLayer {
    var hasParentLayer: Bool { get }
    var holdsAnimations: Bool { get }
    var animationNames: [String] { get }
    func pausableAnimation(named name: String) -> LoomPausableAnimation?
    func removeAnimation(named name: String)
    func forEachPausableChild(_ body: (LoomPausableLayer) -> Void)
}

protocol LoomPauseMarkedLayer: LoomPausableLayer {
    var inactivePauseMark: UInt32 { get set }
}

protocol LoomPausedLayerStore: AnyObject {
    func holdsPaused(_ layer: LoomPausableLayer) -> Bool
    func notePaused(_ layer: LoomPausableLayer)
}

enum LoomInactivePauseTree {
    static func pauseRepeating(in layer: LoomPausableLayer, mark: UInt32 = 0, store: LoomPausedLayerStore) {
        if mark != 0, let own = layer as? LoomPauseMarkedLayer {
            if own.inactivePauseMark == mark { return }
            own.inactivePauseMark = mark
        }
        let names = layer.animationNames
        if !names.isEmpty {
            if layer.holdsAnimations {
                if store.holdsPaused(layer) { return }
            } else if repeatsForever(layer, names: names) {
                layer.pauseAnimations()
                store.notePaused(layer)
                return
            }
        }
        layer.forEachPausableChild { pauseRepeating(in: $0, mark: mark, store: store) }
    }

    static func removeStalledAnimations(in layer: LoomPausableLayer) {
        for name in layer.animationNames {
            guard let animation = layer.pausableAnimation(named: name),
                  LoomInactivePausePolicy.isStalledAnimation(repeatsForever: animation.repeatsForever, isRemovedOnCompletion: animation.isRemovedOnCompletion, key: name) else { continue }
            layer.removeAnimation(named: name)
        }
        layer.forEachPausableChild(removeStalledAnimations)
    }

    static func repeatsForever(_ layer: LoomPausableLayer) -> Bool {
        repeatsForever(layer, names: layer.animationNames)
    }

    private static func repeatsForever(_ layer: LoomPausableLayer, names: [String]) -> Bool {
        names.contains { layer.pausableAnimation(named: $0)?.repeatsForever == true }
    }
}
