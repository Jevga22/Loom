import Foundation
import LoomCore
import LoomGeometry
import XCTest

final class SectionPagesAndOverlayFrameTests: XCTestCase {
    func testOverlayFrameSpanAndScreenClampingEdgeCases() {
        let left = CGRect(x: 0, y: 0, width: 800, height: 600)
        let right = CGRect(x: 800, y: 0, width: 800, height: 600)
        let nearEdge = CGRect(x: 10, y: 10, width: 40, height: 40)
        let farRight = CGRect(x: 900, y: 20, width: 60, height: 40)

        XCTAssertTrue(LoomOverlayFrame.span([]).isNull)
        XCTAssertNil(LoomOverlayFrame.screen(holding: [nearEdge, farRight], of: [left, right]))
        XCTAssertEqual(LoomOverlayFrame.onScreen(spanning: [nearEdge], margin: 30, screens: [left, right]), CGRect(x: 0, y: 0, width: 80, height: 80))
        XCTAssertNil(LoomOverlayFrame.onScreen(spanning: [nearEdge], margin: -25, screens: [left]))
    }
}
