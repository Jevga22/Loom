import LoomCore

final class LoomKeyframeMirror {
    let id: String
    weak var target: LoomKeyframeTarget?
    let flipped: Bool
    let holdsLastFrame: Bool
    let completesWhenCut: Bool
    var applied: LoomKeyframes?
    var completion: (() -> Void)?

    init(id: String, target: LoomKeyframeTarget, flipped: Bool, holdsLastFrame: Bool, completesWhenCut: Bool, completion: (() -> Void)?) {
        self.id = id
        self.target = target
        self.flipped = flipped
        self.holdsLastFrame = holdsLastFrame
        self.completesWhenCut = completesWhenCut
        self.completion = completion
    }
}

extension LoomView {
    @discardableResult
    public func mirrorKeyframes(of id: String, onto target: LoomKeyframeTarget, flipped: Bool = true, holdsLastFrame: Bool = false, completesWhenCut: Bool = false, completion: (() -> Void)? = nil) -> Bool {
        stopMirroringKeyframes(onto: target)
        let mirror = LoomKeyframeMirror(id: id, target: target, flipped: flipped, holdsLastFrame: holdsLastFrame, completesWhenCut: completesWhenCut, completion: completion)
        keyframeMirrors.append(mirror)
        sync(mirror)
        return mirror.applied != nil
    }

    public func stopMirroringKeyframes(onto target: LoomKeyframeTarget) {
        keyframeMirrors.removeAll { mirror in
            guard mirror.target === target || mirror.target == nil else { return false }
            mirror.target?.removeKeyframes()
            return true
        }
    }

    public func forgetKeyframeMirrors() {
        keyframeMirrors.removeAll()
    }

    func syncKeyframeMirrors() {
        keyframeMirrors.removeAll { $0.target == nil }
        for mirror in keyframeMirrors { sync(mirror) }
    }

    private func sync(_ mirror: LoomKeyframeMirror) {
        guard let target = mirror.target else { return }
        let frames = element(id: mirror.id)?.style.keyframes
        guard frames != mirror.applied else { return }
        mirror.applied = frames
        guard let frames else {
            target.removeKeyframes()
            return
        }
        let completion = mirror.completion
        mirror.completion = nil
        let options = LoomKeyframeMirrorOptions(flipped: mirror.flipped, maximumDuration: renderer.limits.duration, maximumRepeats: renderer.limits.repeats, maximumBlur: Double(renderer.limits.blur), holdsLastFrame: mirror.holdsLastFrame, completesWhenCut: mirror.completesWhenCut)
        target.applyKeyframes(frames, options, completion: completion)
    }
}
