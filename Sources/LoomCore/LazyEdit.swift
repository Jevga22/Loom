import Foundation

struct LazyEdit: Equatable {
    let start: Int
    let oldEnd: Int
    let newEnd: Int

    static let discardMinimum = 512
    static let realignBudget = 64
    private static let discardQueue = DispatchQueue(label: "loom.discard", qos: .utility)

    static func discard(_ items: [Value]) {
        discardQueue.async { withExtendedLifetime(items) {} }
    }

    @inline(__always)
    static func identical(_ a: Value, _ b: Value) -> Bool {
        switch (a, b) {
        case let (.record(x), .record(y)): return x.sameStorage(as: y)
        case let (.list(x), .list(y)): return sameListStorage(x, y)
        case let (.spans(x), .spans(y)): return x === y
        case let (.int(x), .int(y)): return x == y
        case let (.double(x), .double(y)): return x.bitPattern == y.bitPattern
        case let (.bool(x), .bool(y)): return x == y
        case let (.string(x), .string(y)): return x.utf8.elementsEqual(y.utf8)
        case (.null, .null): return true
        default: return false
        }
    }

    @inline(__always)
    static func sameListStorage(_ a: [Value], _ b: [Value]) -> Bool {
        if #available(macOS 10.14.4, *) {
            let lhs = a[...], rhs = b[...]
            if lhs.span.isIdentical(to: rhs.span) { return true }
        }
        return a.isEmpty && b.isEmpty
    }

    @inline(__always)
    static func same(_ a: Value, _ b: Value) -> Bool {
        identical(a, b) || a == b
    }

    func forEachAlignedChange(_ old: [Value], _ new: [Value], _ visit: (Int) -> Void) {
        let matchedAtBothEnds = min(start, old.count - oldEnd)
        for i in matchedAtBothEnds..<start where !Self.same(old[i], new[i]) {
            visit(i)
        }
        let delta = newEnd - oldEnd
        for i in oldEnd..<(old.count - matchedAtBothEnds) where !Self.same(old[i], new[i + delta]) {
            visit(i + delta)
        }
    }

    static func find(_ old: [Value], _ new: [Value]) -> LazyEdit {
        let m = old.count, n = new.count
        let limit = Swift.min(m, n)
        guard limit > 0 else { return LazyEdit(start: 0, oldEnd: m, newEnd: n) }
        return old.withBuffer { ob in
            new.withBuffer { nb in
                if m == n && sameListStorage(ob, nb) { return LazyEdit(start: m, oldEnd: m, newEnd: m) }
                func same(_ i: Int, _ j: Int) -> Bool {
                    Self.same(ob[i], nb[j])
                }
                var front = 0, back = 0
                var frontMiss = false, backMiss = false
                while front + back < limit {
                    if !same(front, front) { frontMiss = true; break }
                    front += 1
                    if front + back >= limit { break }
                    if !same(m - 1 - back, n - 1 - back) { backMiss = true; break }
                    back += 1
                }
                let delta = n - m
                if frontMiss {
                    let p = front
                    var a = Swift.max(0, -delta)
                    var budget = realignBudget
                    while p + a < m - back && budget > 0 {
                        if same(p + a, p + a + delta) { return LazyEdit(start: p, oldEnd: p + a, newEnd: p + a + delta) }
                        a += 1
                        budget -= 1
                    }
                    if p + a < m - back {
                        while p + back < limit && same(m - 1 - back, n - 1 - back) { back += 1 }
                    }
                    return LazyEdit(start: p, oldEnd: m - back, newEnd: n - back)
                }
                if backMiss {
                    let oldEnd = m - back, newEnd = n - back
                    var p = Swift.min(oldEnd, newEnd)
                    while p > front && !same(p - 1, p - 1) { p -= 1 }
                    return LazyEdit(start: p, oldEnd: oldEnd, newEnd: newEnd)
                }
                return LazyEdit(start: front, oldEnd: m - back, newEnd: n - back)
            }
        }
    }
}
