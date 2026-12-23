enum ScenePluginPolicy {
    static func premultipliedClearRGBA(packedBGRA bg: UInt32) -> (r: Double, g: Double, b: Double, a: Double) {
        let a = Double(bg >> 24) / 255
        return (Double(bg & 255) / 255 * a, Double((bg >> 8) & 255) / 255 * a, Double((bg >> 16) & 255) / 255 * a, a)
    }

    static func backingScale(windowScale: Double?, screenScale: @autoclosure () -> Double?) -> Double {
        windowScale ?? screenScale() ?? 2
    }

    static func recentInput(now: Double, lastInteraction: Double, ambientAfter: Double) -> Bool {
        now - lastInteraction < ambientAfter
    }

    static func isInputActive(now: Double, lastInteraction: Double, ambientAfter: Double, pressing: Bool, hasKeysDown: Bool, gesture: Bool) -> Bool {
        recentInput(now: now, lastInteraction: lastInteraction, ambientAfter: ambientAfter) || pressing || hasKeysDown || gesture
    }

    static func wantsFullRate(input: Bool, pending: Bool, idleFps: Double, motion: @autoclosure () -> Bool) -> Bool {
        input || pending || (idleFps <= 0 && motion())
    }

    static func targetFps(fullRate: Bool, idleFps: Double, ambientFps: Double) -> Double {
        fullRate ? 0 : (idleFps > 0 ? idleFps : ambientFps)
    }

    static func textureSize(width: Double, height: Double) -> (width: Int, height: Int) {
        (max(1, Int(width)), max(1, Int(height)))
    }

    static func msPerFrame(elapsed: Double, frames: Int) -> Double {
        elapsed * 1000 / Double(frames)
    }
}
