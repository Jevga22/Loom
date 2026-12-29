import CLoomHost
import LoomCore
import LoomGeometry

final class SampledImages {
    private let cache = loom_samples_open()

    deinit { if let cache { loom_samples_close(cache) } }

    func beginFrame() { if let cache { loom_samples_begin(cache) } }

    func discard(_ id: UInt32) { if let cache { loom_samples_discard(cache, id) } }

    func picture(_ id: UInt32, _ sampling: LoomImageSampling, shown: CGSize, registered: LoomLottieImage? = nil) -> UInt32 {
        guard sampling != .linear, let cache else { return id }
        if let registered, registered.id != id || registered.ticket == 0 { return id }
        return loom_samples_get(cache, id, sampling == .nearest, shown.width, shown.height, registered?.ticket ?? 0)
    }
}

extension Painter {
    func sampled(_ id: UInt32, _ sampling: LoomImageSampling, _ c: Canvas, _ picture: CGRect, registered: LoomLottieImage? = nil) -> UInt32 {
        let pixels = CGFloat(c.t.magnitude) * scale
        return sampling == .linear ? id : images.samples.picture(id, sampling, shown: CGSize(width: picture.width * pixels, height: picture.height * pixels), registered: registered)
    }
}
