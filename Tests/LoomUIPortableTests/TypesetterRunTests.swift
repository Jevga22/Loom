import Foundation
import XCTest
@testable import LoomCore

final class TypesetterRunTests: XCTestCase {
    func testRunPreservesSpacingAndTokenFlag() {
        let run = LoomTypesetter.Run("…", kern: 1.5, token: true)
        XCTAssertNil(run.font)
        XCTAssertEqual(run.text, "…")
        XCTAssertEqual(run.kern, 1.5)
        XCTAssertTrue(run.token)
        XCTAssertNotEqual(run, LoomTypesetter.Run("…", kern: 1.5))
    }
}
