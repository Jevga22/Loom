import LoomGeometry
import XCTest
@testable import LoomCompiler
@testable import LoomCore

final class StackShrinkOrderTests: XCTestCase {
    func testWideStackShrinksInLinearTime() throws {
        let rt = try loomRuntime(ShrinkOrderFixture.wide(count: 20_000))
        let le = LoomHostLayout(measurer: ShrinkOrderFixture.Measurer())
        let start = Date()
        le.placePage(rt, in: CGSize(width: 900, height: 100_000))
        XCTAssertLessThan(Date().timeIntervalSince(start), 5)
        XCTAssertEqual(rt.root.children.count, 20_000)
    }
}

enum ShrinkOrderFixture {
    final class Measurer: TextMeasurer {
        func measureText(_ element: Element, maxWidth: CGFloat) -> CGSize {
            let n = CGFloat(element.style.text.utf8.count) * 7.3
            if n <= maxWidth { return CGSize(width: n, height: 17) }
            return CGSize(width: maxWidth, height: 17 * (n / max(1, maxWidth)).rounded(.up))
        }
        func imageSize(_ element: Element) -> CGSize { CGSize(width: 20, height: 20) }
    }

    static func wide(count: Int) -> String {
        let kids = (0..<count).map { i in "Text(\"\(String(repeating: "a", count: 1 + i % 13))\")\(i % 3 == 0 ? ".priority(\(i % 5))" : "")" }
        return "HStack(spacing: 1) { \(kids.joined(separator: " ")) }"
    }
}
