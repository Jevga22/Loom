public struct LoomKeyframeMirrorOptions {
    public var flipped: Bool
    public var maximumDuration: Double
    public var maximumRepeats: Float
    public var maximumBlur: Double
    public var holdsLastFrame: Bool
    public var completesWhenCut: Bool

    public init(flipped: Bool = true, maximumDuration: Double, maximumRepeats: Float, maximumBlur: Double = 0, holdsLastFrame: Bool = false, completesWhenCut: Bool = false) {
        self.flipped = flipped
        self.maximumDuration = maximumDuration
        self.maximumRepeats = maximumRepeats
        self.maximumBlur = maximumBlur
        self.holdsLastFrame = holdsLastFrame
        self.completesWhenCut = completesWhenCut
    }
}

public protocol LoomKeyframeTarget: AnyObject {
    func applyKeyframes(_ k: LoomKeyframes, _ options: LoomKeyframeMirrorOptions, completion: (() -> Void)?)
    func removeKeyframes()
}
