import CLoomBridge
import Foundation

enum LoomImageScopeExit: UInt8 {
    case stays, releases, lingers
}

typealias LoomScopedImagePolicy = LoomImageStoragePolicy

extension LoomScopedImagePolicy {
    init(countLimit: Int, byteLimit: Int, volatileByteLimit: Int?, idleTimeout: TimeInterval, closedScopeGrace: TimeInterval, volatileAfter: TimeInterval, sweepInterval: TimeInterval) {
        self.init(countLimit: countLimit, byteLimit: byteLimit, volatileByteLimit: volatileByteLimit ?? loom_image_volatile_limit(byteLimit),
                  idleTimeout: idleTimeout, closedScopeGrace: closedScopeGrace, volatileAfter: volatileAfter, sweepInterval: sweepInterval)
    }

    func hasExpired(lastUsed: TimeInterval, orphanedAt: TimeInterval?, now: TimeInterval) -> Bool {
        loom_image_expired(self, lastUsed, orphanedAt != nil, orphanedAt ?? 0, now)
    }

    func earliestDue(_ earliest: TimeInterval, lastUsed: TimeInterval, orphanedAt: TimeInterval?, isPurged: Bool, parks: Bool, now: TimeInterval) -> TimeInterval {
        loom_image_due(self, earliest, lastUsed, orphanedAt != nil, orphanedAt ?? 0, isPurged, parks, now)
    }

    func keepsTimer(scheduledAt: TimeInterval?, target: TimeInterval) -> Bool {
        loom_image_keeps_timer(scheduledAt != nil, scheduledAt ?? 0, target)
    }

    func exit(remainingScopes: Int) -> LoomImageScopeExit {
        LoomImageScopeExit(rawValue: loom_image_scope_exit(self, remainingScopes)) ?? .stays
    }
}

enum LoomImageRegions {
    static func pack(_ lengths: [Int], limit: Int) -> [Range<Int>] {
        var ends = lengths
        let count = loom_image_regions(&ends, ends.count, limit)
        return (0..<count).map { ($0 == 0 ? 0 : ends[$0 - 1])..<ends[$0] }
    }
}
