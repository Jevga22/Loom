import LoomCore
@testable import LoomUI
import XCTest

final class ChildDocumentPolicyTests: XCTestCase {
    func testTrustAndInitialOverrides() {
        XCTAssertEqual(LoomChildDocumentPolicy.trust(.app, parent: .user), .user)
        XCTAssertEqual(LoomChildDocumentPolicy.trust(.untrusted, parent: .app), .untrusted)
        let defaults: [String: Value] = ["a": .int(1), "b": .int(2)]
        XCTAssertEqual(LoomChildDocumentPolicy.initialState(defaults, state: .null), defaults)
        XCTAssertEqual(LoomChildDocumentPolicy.initialState(defaults, state: .record(["a": .int(3)])),
                       ["a": .int(3), "b": .int(2)])
    }

    func testWritesOnlyNewAndChangedFields() {
        let old = Value.record(["gone": .int(1), "same": .int(2), "changed": .int(3)])
        let next = Value.record(["same": .int(2), "changed": .int(4), "new": .null])
        var writes: [String: Value] = [:]
        XCTAssertTrue(LoomChildDocumentPolicy.writeChanges(from: old, to: next) { writes[$0] = $1 })
        XCTAssertEqual(writes, ["changed": .int(4), "new": .null])
        XCTAssertFalse(LoomChildDocumentPolicy.writeChanges(from: next, to: .null) { _, _ in XCTFail() })
        XCTAssertFalse(LoomChildDocumentPolicy.writeChanges(from: old, to: .record(["same": .int(2)])) { _, _ in XCTFail() })
    }

    func testThemeRegistrationAndMeasurement() {
        XCTAssertFalse(LoomChildDocumentPolicy.shouldApplyTheme(previous: nil, next: 1))
        XCTAssertFalse(LoomChildDocumentPolicy.shouldApplyTheme(previous: 1, next: 1))
        XCTAssertTrue(LoomChildDocumentPolicy.shouldApplyTheme(previous: 1, next: 2))
        XCTAssertTrue(LoomChildDocumentPolicy.mediaRegistration(hasDocuments: true, hasFactory: false) == true)
        XCTAssertNil(LoomChildDocumentPolicy.mediaRegistration(hasDocuments: false, hasFactory: true))
        XCTAssertEqual(LoomChildDocumentPolicy.mediaRegistration(hasDocuments: false, hasFactory: false), false)
        XCTAssertEqual(LoomChildDocumentPolicy.measurementWidth(42.5), 42.5)
        XCTAssertEqual(LoomChildDocumentPolicy.measurementWidth(.infinity), 10_000)
    }
}
