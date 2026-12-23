import Foundation

enum LoomImageScopeExit: Equatable {
    case stays, releases, lingers
}

struct LoomScopedImagePolicy {
    let countLimit: Int
    let byteLimit: Int
    let volatileByteLimit: Int
    let idleTimeout: TimeInterval
    let closedScopeGrace: TimeInterval
    let volatileAfter: TimeInterval
    let sweepInterval: TimeInterval

    init(countLimit: Int, byteLimit: Int, volatileByteLimit: Int?, idleTimeout: TimeInterval, closedScopeGrace: TimeInterval, volatileAfter: TimeInterval, sweepInterval: TimeInterval) {
        self.countLimit = countLimit
        self.byteLimit = byteLimit
        self.volatileByteLimit = volatileByteLimit ?? (byteLimit > Int.max / 4 ? Int.max : byteLimit * 4)
        self.idleTimeout = idleTimeout
        self.closedScopeGrace = closedScopeGrace
        self.volatileAfter = volatileAfter
        self.sweepInterval = sweepInterval
    }

    func isOverLimit(residentCount: Int, residentCost: Int, volatileCost: Int) -> Bool {
        residentCount > countLimit || residentCost > byteLimit || volatileCost > volatileByteLimit
    }

    func isEvictable(resident: Bool, residentCount: Int, residentCost: Int, volatileCost: Int) -> Bool {
        resident ? residentCount > countLimit || residentCost > byteLimit : volatileCost > volatileByteLimit
    }

    static func evicts(orphaned: Bool, lastUsed: TimeInterval, before otherOrphaned: Bool, _ otherLastUsed: TimeInterval) -> Bool {
        orphaned != otherOrphaned ? orphaned : lastUsed < otherLastUsed
    }

    func hasExpired(lastUsed: TimeInterval, orphanedAt: TimeInterval?, now: TimeInterval) -> Bool {
        if now - lastUsed >= idleTimeout { return true }
        guard let orphanedAt else { return false }
        return now - orphanedAt >= closedScopeGrace
    }

    func mayPark(hasSampleBuffer: Bool, rejected: Bool) -> Bool {
        volatileAfter.isFinite && !hasSampleBuffer && !rejected
    }

    func isIdleEnoughToPark(lastUsed: TimeInterval, now: TimeInterval) -> Bool {
        now - lastUsed >= volatileAfter
    }

    func earliestDue(_ earliest: TimeInterval, lastUsed: TimeInterval, orphanedAt: TimeInterval?, isPurged: Bool, parks: Bool, now: TimeInterval) -> TimeInterval {
        var due = min(earliest, (lastUsed + idleTimeout) - now)
        if let orphanedAt {
            due = min(due, (orphanedAt + closedScopeGrace) - now)
        }
        if isPurged { return 0 }
        return parks ? min(due, (lastUsed + volatileAfter) - now) : due
    }

    func sweepDelay(_ due: TimeInterval) -> TimeInterval {
        max(sweepInterval, max(0, due))
    }

    func keepsTimer(scheduledAt: TimeInterval?, target: TimeInterval) -> Bool {
        guard let scheduledAt else { return false }
        return scheduledAt <= target + 0.05
    }

    func exit(remainingScopes: Int) -> LoomImageScopeExit {
        if remainingScopes > 0 { return .stays }
        return closedScopeGrace <= 0 ? .releases : .lingers
    }
}

enum LoomImageRegions {
    static func pack(_ lengths: [Int], limit: Int) -> [Range<Int>] {
        var regions: [Range<Int>] = []
        var start = 0, bytes = 0
        for (index, length) in lengths.enumerated() {
            if index > start, bytes + length > limit {
                regions.append(start..<index)
                start = index
                bytes = 0
            }
            bytes += length
        }
        if start < lengths.count { regions.append(start..<lengths.count) }
        return regions
    }
}
