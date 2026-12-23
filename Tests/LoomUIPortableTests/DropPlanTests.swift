import XCTest
import LoomCore
import LoomGeometry
@testable import LoomUI

final class DropPlanTests: XCTestCase {
    func testMakeContentsPrefersFileURLsAndSetsKinds() {
        let modern = LoomDropPlan.makeContents(
            fileURLPaths: ["/tmp/a.png"],
            legacyFilenames: ["/tmp/old.png"],
            hasImageType: true,
            hasStringType: true,
            stringValue: "hello",
            boardName: "drag"
        )
        XCTAssertEqual(modern.files, ["/tmp/a.png"])
        XCTAssertEqual(modern.text, "hello")
        XCTAssertEqual(modern.board, "drag")
        XCTAssertTrue(LoomDropPlan.acceptsKind(modern.kinds, DropKinds.files))
        XCTAssertTrue(LoomDropPlan.acceptsKind(modern.kinds, DropKinds.image))
        XCTAssertTrue(LoomDropPlan.acceptsKind(modern.kinds, DropKinds.text))

        let legacy = LoomDropPlan.makeContents(
            fileURLPaths: [],
            legacyFilenames: ["/tmp/legacy.txt"],
            hasImageType: false,
            hasStringType: false,
            stringValue: "ignored",
            boardName: "drag"
        )
        XCTAssertEqual(legacy.files, ["/tmp/legacy.txt"])
        XCTAssertEqual(legacy.text, "")
        XCTAssertEqual(legacy.kinds, DropKinds.files)
    }

    func testClampedShieldAreaAndOperation() {
        let bounds = CGRect(x: 0, y: 0, width: 100, height: 80)
        XCTAssertEqual(
            LoomDropPlan.clampedShieldArea(union: CGRect(x: -10, y: 20, width: 50, height: 40), bounds: bounds),
            CGRect(x: 0, y: 20, width: 40, height: 40)
        )
        XCTAssertNil(LoomDropPlan.clampedShieldArea(union: CGRect(x: 200, y: 0, width: 20, height: 20), bounds: bounds))
        XCTAssertNil(LoomDropPlan.clampedShieldArea(union: .null, bounds: bounds))
        XCTAssertFalse(LoomDropPlan.shouldShowCopyOperation(hasTargets: false))
        XCTAssertTrue(LoomDropPlan.shouldShowCopyOperation(hasTargets: true))
    }
}
