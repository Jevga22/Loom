import XCTest
@testable import LoomUI

final class DocumentTextInputPolicyTests: XCTestCase {
    func testCommandSetsAndValidation() {
        XCTAssertTrue(LoomDocumentTextInputPolicy.requiredActionNames.contains("cut:"))
        XCTAssertTrue(LoomDocumentTextInputPolicy.optionalActionNames.contains("delete:"))
        XCTAssertFalse(LoomDocumentTextInputPolicy.requiredActionNames.contains("selectAll:"))
        XCTAssertFalse(LoomDocumentTextInputPolicy.optionalActionNames.contains("selectAll:"))
        XCTAssertTrue(LoomDocumentTextInputPolicy.validationResult(nil, allows: nil))
        XCTAssertFalse(LoomDocumentTextInputPolicy.validationResult(nil, allows: false))
        XCTAssertTrue(LoomDocumentTextInputPolicy.validationResult(true, allows: false))
    }
}
