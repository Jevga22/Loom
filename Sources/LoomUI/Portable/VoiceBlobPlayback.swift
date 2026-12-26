import Foundation
import LoomCore

struct VoiceBlobLevelTrack: Equatable {
    private static let segmentError: [(count: Int, error: CGFloat)] = [(2, 0.082), (3, 0.026), (4, 0.0104), (6, 0.0027), (8, 0.001)]

    let duration: Double
    let levels: [CGFloat]
    let timing: LoomTiming

    init?(_ level: LoomVoiceBlobLevel, configs: [LoomVoiceBlobConfig], size: CGSize) {
        guard let settle = level.settling else { return nil }
        let amplitude = configs.map { ($0.maxScale - $0.minScale) * max(size.width, size.height) }.max() ?? 0
        let reach = abs(level.target - level.value) * amplitude
        let segments = VoiceBlobLevelTrack.segmentError.first { $0.error * reach < 0.05 }?.count ?? 8
        let a = 60 * log(1 / Double(LoomVoiceBlobLevel.decay)) * settle / Double(segments), e = exp(-a)
        duration = settle
        timing = .bezier(1.0 / 3, a / (1 - e) / 3, 2.0 / 3, 1 - a * e / (1 - e) / 3)
        var levels: [CGFloat] = [], k: CGFloat = 1
        for _ in 0 ... segments {
            levels.append(level.value * k + level.target * (1 - k))
            k *= CGFloat(e)
        }
        self.levels = levels
    }
}
