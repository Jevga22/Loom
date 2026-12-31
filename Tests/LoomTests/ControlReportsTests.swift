import LoomCompiler
import LoomCore
import XCTest

final class ControlReportsTests: XCTestCase {
    private func open(_ view: String) throws -> (LoomLayoutSession, Element) {
        let session = LoomLayoutSession(document: try LoomCompiler.compile("state v = 0\nstate log = \"\"\nVStack { \(view).id(\"it\") }"), measurer: ZeroMeasurer(), visibleRowsOnly: true)
        session.runtime.flush()
        return (session, try XCTUnwrap(LoomInputLookup.element(id: "it", in: session.runtime.root)))
    }

    func testAValueGoesToTheBindingOrElseToTheAction() throws {
        var (session, e) = try open("Slider(value: $v).onChange { log = log + str(newValue) + \";\" }")
        XCTAssertTrue(session.runtime.write(.int(3), to: e))
        XCTAssertEqual([session.runtime.value(of: "v"), session.runtime.value(of: "log")], [.int(3), .string("3;")])
        XCTAssertTrue(session.runtime.write(.int(5), to: e, storing: .int(4)))
        XCTAssertEqual([session.runtime.value(of: "v"), session.runtime.value(of: "log")], [.int(4), .string("3;5;")])
        (session, e) = try open("Slider(0, min: 0, max: 9).onChange { log = log + str(newValue) + \";\" }")
        XCTAssertTrue(session.runtime.write(.int(3), to: e))
        XCTAssertEqual([session.runtime.value(of: "v"), session.runtime.value(of: "log")], [.int(0), .string("3;")])
        (session, e) = try open("Slider(0, min: 0, max: 9)")
        XCTAssertFalse(session.runtime.write(.int(3), to: e))
        XCTAssertEqual(session.runtime.value(of: "v"), .int(0))
    }
}
