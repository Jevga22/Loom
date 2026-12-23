import Foundation
import LoomSIMD

struct LoomAudioPlacement: Equatable {
    let pan: Float
    let attenuation: Float

    init(pan: Float, offset: SIMD3<Float>?, range: Float, rolloff: Float) {
        guard let offset, range > 0 else {
            self.pan = pan
            attenuation = 1
            return
        }
        self.pan = clamp(pan + offset.x / (range * 0.5), -1, 1)
        let distance = simd_length(SIMD2(offset.x, offset.y))
        let nearness = clamp(1 - distance / range, 0, 1)
        let smoothed = nearness * nearness * (3 - 2 * nearness)
        attenuation = rolloff != 1 && rolloff > 0 ? pow(smoothed, rolloff) : smoothed
    }

    func point(around listener: SIMD3<Float>, forward: SIMD3<Float>, up: SIMD3<Float>) -> SIMD3<Float> {
        let right = simd_normalize(simd_cross(forward, up))
        let angle = pan * .pi / 2
        return listener + right * sin(angle) + simd_normalize(forward) * cos(angle)
    }
}

@inline(__always) func clamp<T: Comparable>(_ v: T, _ lo: T, _ hi: T) -> T { min(max(v, lo), hi) }
