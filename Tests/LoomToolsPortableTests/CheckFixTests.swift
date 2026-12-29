import Foundation
import LoomCore
@testable import LoomTools
import XCTest

final class CheckFixTests: XCTestCase {
    func testOnlyMatchingEditsThatDoNotOverlapAreApplied() {
        let one = LoomSourceFix([.init(offset: 3, old: "keyframes", new: "X.keyframes")])
        let stale = LoomSourceFix([.init(offset: 0, old: "zz", new: "X")]), outside = LoomSourceFix([.init(offset: 40, old: "a", new: "X")])
        let overlapping = LoomSourceFix([.init(offset: 0, old: "a", new: "X"), .init(offset: 5, old: "yfram", new: "Y")])
        let result = LoomSourceFix.apply([one, one, overlapping, stale, outside, LoomSourceFix([.init(offset: 0, old: "", new: "X")])], to: "ab keyframes cd")
        XCTAssertEqual(result.text, "ab X.keyframes cd")
        XCTAssertEqual(result.applied, [one])
    }

    func testARepairThatBringsAnErrorOrChangesNothingIsNotTaken() {
        let good = LoomCheckIssue(file: "a", severity: "warning", message: "m", fix: LoomSourceFix([.init(offset: 0, old: "a", new: "x")]))
        let bad = LoomCheckIssue(file: "a", severity: "warning", message: "n", fix: LoomSourceFix([.init(offset: 1, old: "b", new: "y")]))
        let result = LoomCheckFix.run("ab", [good, bad], issues: { $0 }) { text in
            (text.contains("a") ? [good] : []) + [text.contains("y") ? LoomCheckIssue(file: "a", severity: "error", message: "e") : bad]
        }
        XCTAssertEqual(result.text, "xb")
        XCTAssertEqual(result.repaired, [good])
        XCTAssertEqual(result.report, [bad])
    }
}
