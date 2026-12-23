import LoomCore
import XCTest

final class SecretEditTests: XCTestCase {
    private func report(_ kind: String, _ length: Int) -> Value {
        .record(["kind": .string(kind), "length": .int(length)])
    }

    func testAReportHoldsTheLengthAndNeverTheText() {
        XCTAssertEqual(LoomSecretEdit.report("hunter2"), report("type", 7))
        XCTAssertEqual(LoomSecretEdit.report("", kind: .string("delete")), report("delete", 0))
        XCTAssertEqual(LoomSecretEdit.report("né🔑"), report("type", 4))
        for value: Value in [.string("hunter2"), .record(["code": "hunter2", "kind": "paste"]), .record(["text": "hunter2", "start": .int(3)])] {
            XCTAssertFalse("\(LoomSecretEdit.report(value))".contains("hunter2"))
        }
    }

    func testEveryKindOfEditBecomesALength() {
        XCTAssertEqual(LoomSecretEdit.report(.string("12345")), report("type", 5))
        XCTAssertEqual(LoomSecretEdit.report(.record(["code": "123", "kind": "delete"])), report("delete", 3))
        XCTAssertEqual(LoomSecretEdit.report(.record(["code": "123"])), report("type", 3))
        XCTAssertEqual(LoomSecretEdit.report(.record(["text": "ab", "kind": "paste"])), report("type", 2))
        XCTAssertEqual(LoomSecretEdit.report(.record(["code": "1", "text": "ab"])), report("type", 1))
        XCTAssertEqual(LoomSecretEdit.report(.record(["kind": "focus"])), report("type", 0))
        XCTAssertEqual(LoomSecretEdit.report(.null), report("type", 0))
    }
}
