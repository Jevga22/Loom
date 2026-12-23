import Foundation
import LoomCore

struct CounterDeparture: Equatable {
    enum Fade: Equatable {
        case gone
        case uncommitted
        case remaining(TimeInterval)
    }

    let end: TimeInterval
    let fade: Fade

    init(end: TimeInterval, begin: TimeInterval?, time: TimeInterval) {
        self.end = end
        fade = begin.map { $0 > 0 ? .remaining($0 + LoomCounterRoll.timing.duration - time) : .uncommitted } ?? .gone
    }

    func isOver(at now: TimeInterval) -> Bool {
        guard now >= end else { return false }
        switch fade {
        case .gone: return true
        case .uncommitted: return false
        case let .remaining(time): return time <= 0
        }
    }

    func fadeEnd(at now: TimeInterval) -> TimeInterval {
        if case let .remaining(time) = fade { return now + time }
        return end
    }
}

struct CounterSweep {
    static let slack: TimeInterval = 1.0 / 30

    private(set) var due: TimeInterval?

    mutating func plan(at time: TimeInterval) -> Bool {
        guard due == nil else { return false }
        due = time
        return true
    }

    mutating func run<Glyph>(_ leaving: inout [Glyph], at now: TimeInterval, departure: (Glyph) -> CounterDeparture, remove: (Glyph) -> Void) -> TimeInterval? {
        guard let planned = due, planned <= now + 0.001 else { return due }
        due = nil
        var last: TimeInterval = 0
        leaving.removeAll { glyph in
            let departure = departure(glyph)
            guard !departure.isOver(at: now) else {
                remove(glyph)
                return true
            }
            last = max(last, departure.fadeEnd(at: now))
            return false
        }
        if !leaving.isEmpty { due = max(last, now + Self.slack) }
        return due
    }
}

protocol CounterSweepTarget: AnyObject {
    func sweepIfDue(_ now: TimeInterval) -> TimeInterval?
}

final class CounterSweeper {
    private struct Entry { weak var target: CounterSweepTarget? }

    private let now: () -> TimeInterval
    private let schedule: (TimeInterval, @escaping () -> Void) -> Void
    private var entries: [Entry] = []
    private var due = TimeInterval.infinity

    init(now: @escaping () -> TimeInterval, schedule: @escaping (TimeInterval, @escaping () -> Void) -> Void = { DispatchQueue.main.asyncAfter(deadline: .now() + $0, execute: $1) }) {
        self.now = now
        self.schedule = schedule
    }

    func add(_ target: CounterSweepTarget, at time: TimeInterval) {
        entries.append(Entry(target: target))
        arm(time)
    }

    private func arm(_ time: TimeInterval) {
        guard time < due else { return }
        due = time
        schedule(max(0, time - now())) { [weak self] in self?.fire() }
    }

    private func fire() {
        due = .infinity
        let list = entries
        entries = []
        let now = now()
        var next = TimeInterval.infinity
        var seen = Set<ObjectIdentifier>()
        for entry in list {
            guard let target = entry.target, seen.insert(ObjectIdentifier(target)).inserted, let time = target.sweepIfDue(now) else { continue }
            entries.append(entry)
            next = min(next, time)
        }
        if next < .infinity { arm(next) }
    }
}
