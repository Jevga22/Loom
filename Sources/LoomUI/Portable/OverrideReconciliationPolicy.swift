import Foundation

public enum LoomOverrideOutcome: Equatable {
    case current
    case reapplied
    case pending(String)
    case failed(String)
    case skipped(String)
}

struct LoomOverrideReconciliationPolicy {
    static let maxOverrides = 64
    static let sourceUnavailable = "the new screen's source is not available yet"

    enum Candidate: Equatable {
        case apply(String)
        case pending(String)
    }

    let stored: LoomOverrideRecord?
    let hash: String

    private var record: LoomOverrideRecord? {
        stored.flatMap { $0.source == hash ? $0 : nil }
    }

    func outcome(for current: LoomOverrideBase) -> LoomOverrideOutcome? {
        guard let record else { return nil }
        if record.state == .failed { return .failed(record.reason) }
        if record.state.isActive, record.base?.isSameScreen(as: current) == true { return .current }
        return nil
    }

    func candidate(text: String, newBase: String) -> Candidate {
        let unknown = Candidate.pending("the change's base is unknown, so it can't be merged")
        guard let record, record.base != nil, !record.baseSource.isEmpty else { return unknown }
        if record.baseSource == LoomOverrideRecord.sha256(newBase) { return .apply(text) }
        guard let oldBase = LoomTextMerge.reverse(record.diff, appliedTo: text),
              LoomOverrideRecord.sha256(oldBase) == record.baseSource else { return unknown }
        switch LoomTextMerge.merge(base: oldBase, ours: text, theirs: newBase) {
        case let .merged(merged):
            return .apply(merged)
        case let .conflict(count):
            let parts = count == 1 ? "1 part" : "\(count) parts"
            return .pending("the change conflicts with \(parts) of the new screen")
        case .tooDifferent:
            return .pending("the new screen is too different to merge the change")
        }
    }

    func pendingRecord(id: String, reason: String, at date: Date) -> LoomOverrideRecord? {
        var next: LoomOverrideRecord
        if let record {
            next = record
        } else {
            next = LoomOverrideRecord(id: id, base: nil, baseSource: "", source: hash, request: stored?.request ?? "", diff: "",
                                      created: stored?.created ?? date, updated: date, state: .pending)
        }
        if let stored, stored == next, stored.state == .pending, stored.reason == reason {
            return nil
        }
        next.state = .pending
        next.reason = LoomOverrideRecord.bounded(reason, LoomOverrideRecord.maxReason)
        next.updated = date
        return next
    }
}
