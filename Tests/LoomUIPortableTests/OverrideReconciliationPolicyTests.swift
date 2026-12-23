import XCTest
@testable import LoomUI

final class OverrideReconciliationPolicyTests: XCTestCase {
    let base = LoomOverrideBase(flavour: "app", build: "1", revision: 1, abi: "a", screen: "s")
    let old = "a\nb\nc"
    let text = "A\nb\nc"

    func testMatchingRecordAndChangedSource() throws {
        let now = Date()
        var record = LoomOverrideRecord(id: "s", base: base, baseSource: LoomOverrideRecord.sha256(old), source: LoomOverrideRecord.sha256(text),
                                        request: "edit", diff: "", created: now, updated: now, state: .reapplied)
        let active = LoomOverrideReconciliationPolicy(stored: record, hash: record.source)
        XCTAssertEqual(active.outcome(for: base), .current)
        XCTAssertEqual(active.candidate(text: text, newBase: old), .apply(text))
        var changed = base
        changed.build = "2"
        XCTAssertNil(active.outcome(for: changed))
        record.state = .failed
        record.reason = "failed"
        XCTAssertEqual(LoomOverrideReconciliationPolicy(stored: record, hash: record.source).outcome(for: changed), .failed("failed"))

        let edit = LoomOverrideReconciliationPolicy(stored: record, hash: LoomOverrideRecord.sha256(old))
        XCTAssertNil(edit.outcome(for: base))
        let reason = LoomOverrideReconciliationPolicy.sourceUnavailable
        let pending = try XCTUnwrap(edit.pendingRecord(id: "s", reason: reason, at: now))
        XCTAssertNil(pending.base)
        XCTAssertEqual(pending.request, "edit")
        XCTAssertEqual(pending.source, edit.hash)
        XCTAssertNil(LoomOverrideReconciliationPolicy(stored: pending, hash: edit.hash).pendingRecord(id: "s", reason: reason, at: now))
    }

    func testMergeRequiresVerifiedBase() throws {
        let diff = try XCTUnwrap(LoomTextMerge.unifiedDiff(from: old, to: text, name: "s.loom"))
        var record = LoomOverrideRecord(id: "s", base: base, baseSource: LoomOverrideRecord.sha256(old), source: LoomOverrideRecord.sha256(text),
                                        request: "", diff: diff, created: Date(), updated: Date(), state: .pending)
        let policy = LoomOverrideReconciliationPolicy(stored: record, hash: record.source)
        XCTAssertEqual(policy.candidate(text: text, newBase: "a\nb\nC"), .apply("A\nb\nC"))
        XCTAssertEqual(policy.candidate(text: text, newBase: "X\nb\nc"), .pending("the change conflicts with 1 part of the new screen"))
        record.baseSource = LoomOverrideRecord.sha256("other")
        let mismatch = LoomOverrideReconciliationPolicy(stored: record, hash: record.source)
        XCTAssertEqual(mismatch.candidate(text: text, newBase: old), .pending("the change's base is unknown, so it can't be merged"))
    }
}
