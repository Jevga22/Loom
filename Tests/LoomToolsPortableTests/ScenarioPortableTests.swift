import LoomCore
@testable import LoomTools
import XCTest

final class ScenarioPortableTests: XCTestCase {
    private func assertThrows<T>(_ message: String, _ body: @autoclosure () throws -> T, line: UInt = #line) {
        XCTAssertThrowsError(try body(), line: line) { XCTAssertEqual(String(describing: $0), message, line: line) }
    }

    func testNamedScenariosInheritTheBaseOfAJSONMock() throws {
        let file = try LoomScenarioFile(json: [
            "theme": "dark",
            "width": 320,
            "state": ["user": ["name": "Ann", "age": 30], "open": false],
            "scenarios": ["wide": ["width": 640, "state": ["user": ["age": 31]]], "alone": ["actions": []]]
        ])
        XCTAssertEqual(file.names, ["default", "alone", "wide"])
        let base = try file.resolve(nil)
        XCTAssertEqual(base.width, 320)
        let wide = try file.resolve("wide")
        XCTAssertEqual(wide.theme, "dark")
        XCTAssertEqual(wide.width, 640)
        XCTAssertEqual(wide.state["open"], false)
        XCTAssertEqual(wide.state["user"]?.fixtureFields, ["name": "Ann", "age": 31])
        assertThrows("unknown scenario tall. Available: default, alone, wide", try file.resolve("tall"))
    }

    func testLoomMockReadsNamedArgumentsRecordsAndLibraries() throws {
        let file = try LoomScenarioFile(loom: """
        scenario "default" { state(count: 1, title: "A") state(count: 2) theme("light") }
        scenario "offline" { library("net.load", null) direction("rtl") }
        """)
        let base = try file.resolve(nil)
        XCTAssertEqual(base.state, ["count": 2, "title": "A"])
        XCTAssertEqual(base.theme, "light")
        let offline = try file.resolve("offline")
        XCTAssertEqual(offline.state, base.state)
        XCTAssertEqual(offline.direction, "rtl")
        XCTAssertEqual(offline.libraries, ["net.load": .null])
        assertThrows("line 1: expected named arguments or a record", try LoomScenarioFile(loom: #"scenario "a" { state(1) }"#))
        assertThrows("line 1: expected one argument", try LoomScenarioFile(loom: #"scenario "a" { theme("dark", "light") }"#))
    }

    func testInvalidFieldsAreRefused() {
        assertThrows("expected a scenario object", try LoomScenarioFile(json: 1))
        assertThrows("scenarios must be named objects", try LoomScenarioFile(json: ["scenarios": ["a": 1]]))
        assertThrows("unknown scenario field colour", try LoomScenarioFile(json: ["colour": "red"]))
        assertThrows("theme must be light or dark", try LoomScenarioFile(json: ["theme": "sepia"]))
        assertThrows("direction must be ltr or rtl", try LoomScenarioFile(json: ["direction": "up"]))
        assertThrows("width must be between 1 and 2048", try LoomScenarioFile(json: ["width": 0]))
        assertThrows("height must be between 1 and 2048", try LoomScenarioFile(json: ["height": 2049]))
        assertThrows("strings must contain strings", try LoomScenarioFile(json: ["strings": ["a": 1]]))
    }

    func testValidationChecksSlotsActionsAndMockedLibraries() throws {
        func validate(_ change: (inout LoomScenario) -> Void) throws {
            var scenario = LoomScenario()
            change(&scenario)
            try scenario.validate(document: Document(), registry: LoomLibraries())
        }
        try validate { $0.actions = [["tap": "save"], ["select": ["tabs", 1]], ["advance": 25], ["handle": ["name": "move", "args": [2]]]] }
        assertThrows("unknown scenario state slot missing", try validate { $0.state = ["missing": 1] })
        assertThrows("unknown mocked library function net.load", try validate { $0.libraries = ["net.load": 1] })
        assertThrows(#"scenario action tap has the wrong form; write {"tap": "id"}"#, try validate { $0.actions = [["tap": 1]] })
        assertThrows(#"scenario action select has the wrong form; write {"select": ["id", 1]}"#, try validate { $0.actions = [["select": ["tabs"]]] })
        XCTAssertThrowsError(try validate { $0.actions = [["jump": 1]] })
        XCTAssertThrowsError(try validate { $0.actions = [["tap": "a", "key": "down"]] })
    }
}
