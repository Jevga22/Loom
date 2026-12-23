import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class DocumentModalLifecycleTests: XCTestCase {
    func testResizeValuesAndShouldRelayoutContent() {
        let merged = LoomDocumentModal.resizeValues(
            ["title": .string("Info"), "requested": .list([.double(1), .double(1)])],
            size: CGSize(width: 320, height: 240)
        )
        XCTAssertEqual(merged["title"], .string("Info"))
        XCTAssertEqual(merged["requested"], .list([.double(320), .double(240)]))

        var evaluated = false
        let size = CGSize(width: 320, height: 240)
        let other = CGSize(width: 360, height: 240)
        XCTAssertTrue(LoomDocumentModal.shouldRelayoutContent(before: size, page: other, contentSize: { evaluated = true; return other }(), resizing: false))
        XCTAssertFalse(evaluated)
        XCTAssertFalse(LoomDocumentModal.shouldRelayoutContent(before: size, page: size, contentSize: { evaluated = true; return other }(), resizing: false))
        XCTAssertFalse(evaluated)
        XCTAssertFalse(LoomDocumentModal.shouldRelayoutContent(before: size, page: size, contentSize: { evaluated = true; return size }(), resizing: true))
        XCTAssertTrue(evaluated)
        XCTAssertTrue(LoomDocumentModal.shouldRelayoutContent(before: size, page: size, contentSize: other, resizing: true))
    }

    func testMorphBorderAndInteractionContentAnchorValidity() {
        XCTAssertEqual(LoomDocumentModal.morphBorder(borderWidth: 1.5, alpha: 0.25), 1.5)
        XCTAssertNil(LoomDocumentModal.morphBorder(borderWidth: 0, alpha: 0.25))
        XCTAssertNil(LoomDocumentModal.morphBorder(borderWidth: -1, alpha: 0.25))
        XCTAssertNil(LoomDocumentModal.morphBorder(borderWidth: 1, alpha: 0))
        XCTAssertNil(LoomDocumentModal.morphBorder(borderWidth: 1, alpha: -0.1))
        XCTAssertNil(LoomDocumentModal.morphBorder(borderWidth: .nan, alpha: 1))

        XCTAssertTrue(InteractionContentAnchor.isValid(CGRect(x: 10, y: 20, width: 30, height: 40)))
        XCTAssertTrue(InteractionContentAnchor.isValid(CGRect(x: -10, y: -20, width: 30, height: 40)))
        XCTAssertFalse(InteractionContentAnchor.isValid(.zero))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: 0, width: 0, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: 0, width: 10, height: 0)))
        XCTAssertFalse(InteractionContentAnchor.isValid(.null))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: CGFloat.nan, y: 0, width: 10, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: CGFloat.nan, width: 10, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: -CGFloat.infinity, y: 0, width: 10, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: CGFloat.infinity, width: 10, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: 0, width: CGFloat.infinity, height: 10)))
        XCTAssertFalse(InteractionContentAnchor.isValid(CGRect(x: 0, y: 0, width: 10, height: -CGFloat.infinity)))
    }
}
