import Foundation
import LoomCore

enum LoomKeyframeSamples {
    static func sweep(_ angles: [Double], times: [Double]?, controls: (Int) -> (Double, Double, Double, Double)) -> [(angle: Double, time: Double)] {
        let count = angles.count
        let keys = times.flatMap { $0.count == count ? $0 : nil } ?? (0..<count).map { Double($0) / Double(max(1, count - 1)) }
        var samples = [(angle: angles[0], time: keys[0])]
        for index in 0..<(count - 1) {
            let (x1, y1, x2, y2) = controls(index)
            let linear = x1 == 0 && y1 == 0 && x2 == 1 && y2 == 1
            let turn = angles[index + 1] - angles[index], span = keys[index + 1] - keys[index]
            let steps = min(48, max(linear ? 1 : 8, Int(min(48, (abs(turn) / (.pi / 12) - 1e-9).rounded(.up)))))
            for step in 1...steps {
                let share = Double(step) / Double(steps)
                let eased = linear ? share : LoomCurve.bezier(x1, y1, x2, y2, share)
                samples.append((angles[index] + turn * eased, keys[index] + span * share))
            }
        }
        return samples
    }
}
