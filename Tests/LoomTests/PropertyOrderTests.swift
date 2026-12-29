import XCTest
@testable import LoomCompiler
import LoomCore

final class PropertyOrderTests: XCTestCase {
    func testComponentAndCallerOverridesKeepTheirFinalPositions() throws {
        let document = try LoomCompiler.compile("""
        component Label() {
            Text("hello").opacity(0.1).frame(width: 10, height: 12).opacity(0.2)
        }
        Label().frame(width: 30).id("label").opacity(0.8)
        """)
        let props = document.nodes[Int(document.root)].props
        XCTAssertEqual(props.map(\.key), [.text, .height, .width, .id, .opacity])
        XCTAssertEqual(props.last?.value, .constant(.double(0.8)))
    }
}
