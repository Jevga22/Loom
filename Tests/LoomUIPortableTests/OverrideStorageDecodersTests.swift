import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class OverrideStorageDecodersTests: XCTestCase {
    let date = Date(timeIntervalSince1970: 123.5)

    func testRecordDiffAndScreenID() throws {
        let record = LoomOverrideRecord(id: "home", base: nil, baseSource: "a", source: "b", request: "edit",
                                        diff: "+é", created: date, updated: date, state: .pending, redoRequested: date, attempts: 2)
        let data = try record.encoded()
        XCTAssertEqual(try LoomOverrideRecord(data: data, isValidScreenID: { $0 == "home" }), record)
        XCTAssertThrowsError(try LoomOverrideRecord(data: data, isValidScreenID: { _ in false }))
        var json = record.json
        json["diff"] = nil
        json["diffBase64"] = Data(record.diff.utf8).base64EncodedString()
        let encoded = try JSONSerialization.data(withJSONObject: json)
        XCTAssertEqual(try LoomOverrideRecord(data: encoded, isValidScreenID: { _ in true }), record)
        var padded = data
        padded.append(Data(repeating: 32, count: LoomOverrideRecord.maxBytes + 1 - data.count))
        XCTAssertThrowsError(try LoomOverrideRecord(data: padded, isValidScreenID: { _ in true }))
    }

    func testHistoryVersionsAndLimits() throws {
        let version = LoomOverrideHistory.Version(version: 2, request: "edit", date: date, summary: "change", source: "b")
        var history = LoomOverrideHistory(id: "components", current: 2, created: date, versions: [version])
        func decode() throws -> LoomOverrideHistory {
            try LoomOverrideHistory(data: history.encoded(), isValidScreenID: { _ in false })
        }
        XCTAssertEqual(try decode(), history)
        XCTAssertEqual(LoomOverrideHistory.fileName(id: history.id), "components.loom.history")
        history.id = "home"
        XCTAssertThrowsError(try decode())
        history.id = "components"
        history.current = 1
        XCTAssertThrowsError(try decode())
        history.current = 0
        history.versions.append(version)
        XCTAssertThrowsError(try decode())
        history.versions = (1...LoomOverrideHistory.maxVersions).map { number in
            var entry = version
            entry.version = number
            return entry
        }
        XCTAssertEqual(try decode(), history)
        history.versions[0].version = 0
        XCTAssertThrowsError(try decode())
        history.versions[0].version = 1
        var extra = version
        extra.version = LoomOverrideHistory.maxVersions + 1
        history.versions.append(extra)
        XCTAssertThrowsError(try decode())
        history.versions = [version]
        history.versions[0].source = String(repeating: "é", count: LoomRuntimeLimits.sourceBytes / 2 + 1)
        XCTAssertThrowsError(try decode())
    }
}
