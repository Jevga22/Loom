import LoomCompiler
import LoomCore
import XCTest

final class FillAlignmentTests: XCTestCase {
    func testTheAlignmentIsKept() throws {
        let filled = try LoomCompiler.compile("ZStack { Text(\"Name\") }.fillWidth(alignment: .leading)")
        let written = try LoomCompiler.compile("ZStack { Text(\"Name\") }.frame(alignment: .leading).fillWidth()")
        XCTAssertEqual(filled.encoded(), written.encoded())
    }
}
