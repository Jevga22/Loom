import Foundation

enum LoomScrollMotionPlan {
    static func resolvedScreenRate(_ rate: Int?) -> Int {
        rate ?? 60
    }
}
