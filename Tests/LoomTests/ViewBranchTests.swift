import LoomCompiler
import LoomCore
import XCTest

final class ViewBranchTests: XCTestCase {
    private let row = """
    component Row(title, icon = null) {
      if icon != null { HStack { Image(icon) Text(title) } } else { Text(title).padding(4) }
    }

    """

    func testABranchThatIsNeverShownIsBuiltOnce() throws {
        func nodes(_ count: Int) throws -> Int {
            let rows = (0..<count).map { "Row(\"row \($0)\")" }.joined(separator: "\n")
            return try LoomCompiler.compile(row + "VStack {\n\(rows)\n}").nodes.count
        }
        XCTAssertEqual(try nodes(40) - nodes(20), 20)
    }

    func testAComponentCanCallItselfUntilItsConditionIsFalse() throws {
        for body in ["if n > 0 { Text(\"\\(n)\") Steps(n - 1) }", "if n == 0 { Text(\"0\") } else { Text(\"\\(n)\") Steps(n - 1) }"] {
            let document = try LoomCompiler.compile("component Steps(n) { \(body) }\nVStack { Steps(3) }")
            let shown = document.nodes[Int(document.root)].children.count
            XCTAssertEqual(shown, body.contains("else") ? 4 : 3)
        }
    }
}
