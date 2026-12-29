import XCTest
import LoomCompiler
import LoomCore

final class CRLFSplitTests: XCTestCase {
    private func split(_ text: String, _ delimiter: String = "\r\n") throws -> Value? {
        let source = #"""
        state output = []
        on run(body, delimiter) { output = split(body, delimiter) }
        Text("x")
        """#
        let runtime = LoomRustSession(document: try LoomCompiler.compile(source), trust: .app)
        XCTAssertTrue(runtime.handle("run", [.string(text), .string(delimiter)]))
        return runtime.value(of: "output")
    }

    func testCRLFSplitKeepsStringAndCollectionLimits() throws {
        let admitted = String(repeating: "\r\n", count: VM.collectionLimit - 1)
        XCTAssertEqual(try split(admitted)?.asList?.count, VM.collectionLimit)
        XCTAssertEqual(try split(admitted + "\r\n"), .null)
        XCTAssertEqual(try split(String(repeating: "n", count: VM.stringLimit + 1)), .null)
        XCTAssertEqual(try split("a\r\nb", ""), .null)
    }
}
