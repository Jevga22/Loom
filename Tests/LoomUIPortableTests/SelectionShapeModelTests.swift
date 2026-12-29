import XCTest
import LoomCore
@testable import LoomUI

final class SelectionShapeModelTests: XCTestCase {
    func testOverlappingRowsShareOneGroupAtTheirMiddleEdge() {
        let groups = LoomSelectionShapeModel.groups([
            CGRect(x: 0, y: 0, width: 100, height: 10),
            CGRect(x: 10, y: 8, width: 50, height: 10),
        ])
        XCTAssertEqual(groups.count, 1)
        XCTAssertEqual(groups[0].count, 2)
        XCTAssertEqual(groups[0][0].maxY, 9)
        XCTAssertEqual(groups[0][1].minY, 9)
        XCTAssertEqual(groups[0][1].maxY, 18)
    }

    func testSeparatedRowsStayInDifferentGroups() {
        let groups = LoomSelectionShapeModel.groups([
            CGRect(x: 0, y: 0, width: 100, height: 10),
            CGRect(x: 10, y: 30, width: 50, height: 10),
        ])
        XCTAssertEqual(groups.count, 2)
    }
}
