import XCTest
@_spi(LoomTools) @testable import LoomUI

final class CompilationTests: XCTestCase {
    func testFailureDescriptionAndMayImportModules() {
        XCTAssertEqual(LoomCompilation.Failure(message: "boom").description, "boom")
        XCTAssertEqual(LoomCompilation.Failure(message: "bad", line: 3, column: 7).description, "3:7: bad")
        XCTAssertTrue(LoomCompilation.mayImportModules("import \"other.loom\""))
        XCTAssertFalse(LoomCompilation.mayImportModules("Text(\"hello\")"))
    }

    func testCapturingWarningsIsolatesThreadLocalCapture() {
        let (value, captured) = LoomCompilation.capturingWarnings {
            LoomCompilation.lastWarnings = [LoomCompilation.Failure(message: "warn", line: 1, column: 2, transient: true)]
            return 42
        }
        XCTAssertEqual(value, 42)
        XCTAssertEqual(captured.count, 1)
        XCTAssertEqual(captured[0].message, "warn")
        XCTAssertTrue(captured[0].transient)
    }
}
