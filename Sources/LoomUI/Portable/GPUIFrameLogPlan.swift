import Foundation

enum LoomGPUIFrameLogPlan {
    static let interval = 240
    static let expectedRendererMetricCount = 11

    static func shouldFlush(frameCount: Int) -> Bool {
        frameCount == interval
    }

    static func hasRendererMetrics(count: Int) -> Bool {
        count == expectedRendererMetricCount
    }

    static func resolvedPastMetrics(_ past: [Double], currentCount: Int) -> [Double] {
        past.count == currentCount ? past : Array(repeating: 0, count: currentCount)
    }

    static func millisecondsPerFrame(_ seconds: Double, interval: Int = interval) -> Double {
        seconds * 1000 / Double(interval)
    }

    static func deltaPerFrame(current: Double, previous: Double, interval: Int = interval) -> Double {
        (current - previous) / Double(interval)
    }

    static func averagePerFrame(_ total: Int, interval: Int = interval) -> Int {
        total / interval
    }
}
