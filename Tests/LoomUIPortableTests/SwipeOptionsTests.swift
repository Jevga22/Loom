import LoomCore
import XCTest

final class SwipeOptionsTests: XCTestCase {
    private func record(_ fields: [String: Value]) -> LoomRecord { LoomRecord(fields) }
    private func option(_ id: String, _ fields: [String: Value] = [:]) -> Value { .record(record(fields.merging(["id": .string(id)]) { $1 })) }

    func testAnOptionFillsWhatTheDocumentLeavesOut() throws {
        let plain = try XCTUnwrap(LoomSwipeOptionFields(option("pin")))
        XCTAssertEqual([plain.title, plain.icon, plain.group], ["pin", "", "pin"])
        XCTAssertEqual([plain.destructive, plain.fill, plain.closeOnUpdate], [false, false, false])
        XCTAssertNil(plain.color)
        let full = try XCTUnwrap(LoomSwipeOptionFields(option("delete", [
            "title": "Delete", "icon": "trash", "color": "#ff0000ff", "iconColor": "white", "textColor": "red", "destructive": .bool(true),
            "fill": .bool(true), "closeOnUpdate": .bool(true), "animationGroup": "remove",
        ])))
        XCTAssertEqual([full.title, full.icon, full.group], ["Delete", "trash", "remove"])
        XCTAssertEqual([full.color, full.iconColor, full.textColor], [.rgba(0xff00_00ff), .token("white"), .token("red")])
        XCTAssertEqual([full.destructive, full.fill, full.closeOnUpdate], [true, true, true])
        XCTAssertNotEqual(plain, full)
    }

    func testOnlyRecordsAreOptions() {
        XCTAssertEqual(LoomSwipeOptionFields.list(.list([option("a"), .string("b"), .null, option("c")])).map(\.id), ["a", "c"])
        XCTAssertEqual(LoomSwipeOptionFields.list(option("a")), [])
        XCTAssertEqual(LoomSwipeOptionFields.list(nil), [])
    }

    func testEachDirectionShowsItsSideFromTheEdgeInwards() {
        let lists = LoomSwipeOptionLists(record(["leading": .list([option("pin"), option("read")]), "trailing": .list([option("archive"), option("delete")])]))
        func ids(_ direction: CGFloat, _ rightToLeft: Bool) -> [String] { lists.options(direction: direction, rightToLeft: rightToLeft).map(\.id) }
        XCTAssertEqual(ids(1, false), ["pin", "read"])
        XCTAssertEqual(ids(-1, false), ["archive", "delete"])
        XCTAssertEqual(ids(1, true), ["delete", "archive"])
        XCTAssertEqual(ids(-1, true), ["read", "pin"])
    }

    func testListsChangeWithTheirOptions() {
        let one = record(["leading": .list([option("pin")])])
        XCTAssertEqual(LoomSwipeOptionLists(one), LoomSwipeOptionLists(record(["leading": .list([option("pin")]), "edge": 20])))
        XCTAssertNotEqual(LoomSwipeOptionLists(one), LoomSwipeOptionLists(record(["trailing": .list([option("pin")])])))
        XCTAssertNotEqual(LoomSwipeOptionLists(one), LoomSwipeOptionLists(record(["leading": .list([option("pin", ["title": "Pin"])])])))
    }

    func testARowOffersASwipeWhenOneSideHasOptions() {
        let options = Value.list([option("pin")])
        XCTAssertTrue(LoomSwipeOptionLists.isOffered(record(["leading": options])))
        XCTAssertTrue(LoomSwipeOptionLists.isOffered(record(["leading": .list([]), "trailing": options])))
        XCTAssertFalse(LoomSwipeOptionLists.isOffered(record(["leading": .list([])])))
        XCTAssertFalse(LoomSwipeOptionLists.isOffered(record(["leading": .bool(true)])), "only a drag may name a side without options")
        XCTAssertFalse(LoomSwipeOptionLists.isOffered(record([:])))
    }

    func testADragStartsOnlyTowardsAnAllowedSide() {
        let fields = record(["drag": .bool(true), "leading": .bool(true), "trailing": .bool(false)])
        XCTAssertTrue(LoomSwipeOptionLists.drags(fields))
        XCTAssertTrue(LoomSwipeOptionLists.isOffered(fields))
        XCTAssertFalse(LoomSwipeOptionLists.isOffered(record(["drag": .bool(true), "leading": .bool(false)])))
        XCTAssertFalse(LoomSwipeOptionLists.drags(record(["leading": .bool(true)])))
        func allows(_ direction: CGFloat, _ rightToLeft: Bool) -> Bool { LoomSwipeOptionLists.allowsDrag(fields, direction: direction, rightToLeft: rightToLeft) }
        XCTAssertEqual([allows(1, false), allows(-1, false), allows(1, true), allows(-1, true)], [true, false, false, true])
    }

    func testAnEdgeZoneClaimsBothEndsOfTheRow() {
        let fields = record(["edge": 20])
        func claims(_ x: CGFloat) -> Bool { LoomSwipeOptionLists.edgeClaims(fields) { (x, 100) } }
        XCTAssertEqual([0, 20, 20.5, 79.5, 80, 100].map(claims), [true, true, false, false, true, true])
        for open in [record([:]), record(["edge": 0]), record(["edge": -5])] {
            XCTAssertTrue(LoomSwipeOptionLists.edgeClaims(open) {
                XCTFail("without a zone the row is not measured")
                return (50, 100)
            })
        }
    }

    func testVelocityCoversTheLastTenthOfASecond() {
        var samples = LoomSwipeSamples()
        XCTAssertEqual(samples.velocity(at: 0), 0)
        samples.add(0, at: 10)
        XCTAssertEqual(samples.velocity(at: 10), 0)
        samples.add(50, at: 10.0625)
        XCTAssertEqual(samples.velocity(at: 10.0625), 800, accuracy: 1e-6)
        samples.add(60, at: 10.125)
        XCTAssertEqual(samples.velocity(at: 10.125), 160, accuracy: 1e-6, "the first sample is too old")
        XCTAssertEqual(samples.velocity(at: 10.22), 160, accuracy: 1e-6)
        XCTAssertEqual(samples.velocity(at: 10.25), 0, "a finger that rested has no velocity")
        XCTAssertEqual(samples.translation, 60)
    }

    func testTwoSamplesTooCloseInTimeHaveNoVelocity() {
        var samples = LoomSwipeSamples()
        XCTAssertNil(samples.lastInterval)
        samples.add(0, at: 1)
        XCTAssertNil(samples.lastInterval)
        samples.add(10, at: 1.0078125)
        XCTAssertEqual(samples.velocity(at: 1.0078125), 0)
        XCTAssertEqual(samples.lastInterval, 0.0078125)
        samples.add(20, at: 1.015625)
        XCTAssertEqual(samples.velocity(at: 1.015625), 1280, accuracy: 1e-6)
    }

    func testAReportCountsTowardsTheLeadingEdge() {
        func report(_ translation: CGFloat, _ velocity: CGFloat, width: CGFloat = 200, rightToLeft: Bool = false) -> [Value?] {
            guard case let .record(r) = LoomSwipeSamples.report(phase: "changed", translation: translation, velocity: velocity, width: width, rightToLeft: rightToLeft) else { return [] }
            return [r["phase"], r["progress"], r["translation"], r["velocity"]]
        }
        XCTAssertEqual(report(50, 300), ["changed", .double(0.25), .double(50), .double(300)])
        XCTAssertEqual(report(50, 300, rightToLeft: true), ["changed", .double(-0.25), .double(-50), .double(-300)])
        XCTAssertEqual(report(500, 0), ["changed", .double(1), .double(500), .double(0)])
        XCTAssertEqual(report(-500, 0), ["changed", .double(-1), .double(-500), .double(0)])
        XCTAssertEqual(report(50, 0, width: 0), ["changed", .double(0), .double(50), .double(0)])
    }
}
