#if DEBUG || os(Linux) || os(Windows)
@testable import LoomUI
import XCTest

private final class Member: GPUIRosterMember {
    var index = -1
    var id: ObjectIdentifier { ObjectIdentifier(self) }
}

final class GPUIRosterTests: XCTestCase {
    private func roster(_ count: Int) -> GPUIRoster<Member> {
        var roster = GPUIRoster<Member>()
        for _ in 0 ..< count {
            let member = Member()
            roster.add(member, as: member.id)
        }
        return roster
    }

    func testAnyLayerCanLeave() {
        var roster = roster(5)
        for place in [1, 3, 0, 1, 0] {
            let count = roster.members.count, member = roster.members[place]
            XCTAssertTrue(roster[member.id] === member)
            roster.remove(member, as: member.id)
            XCTAssertNil(roster[member.id])
            XCTAssertEqual(roster.members.map(\.index), Array(0 ..< count - 1))
            XCTAssertTrue(roster.members.allSatisfy { roster[$0.id] === $0 })
        }
    }

    func testAnEmptyRosterKnowsNobody() {
        var roster = roster(3)
        let known = roster.members
        roster.removeAll()
        XCTAssertTrue(roster.members.isEmpty)
        XCTAssertTrue(known.allSatisfy { roster[$0.id] == nil })
        XCTAssertEqual(roster.checksPerFrame, 0)
    }

    func testEveryLayerIsCheckedInTurn() {
        XCTAssertEqual([1, 2, 3, 2880, 9600].map { roster($0).checksPerFrame }, [1, 2, 2, 3, 10])
        for count in [1, 2, 7, 3000] {
            var roster = roster(count), seen = Set<ObjectIdentifier>()
            for _ in 0 ..< count { seen.insert(roster.nextToCheck().id) }
            XCTAssertEqual(seen.count, count)
        }
    }

    func testTheTurnGoesOnWhenLayersLeave() {
        var roster = roster(6)
        for _ in 0 ..< 4 { _ = roster.nextToCheck() }
        while roster.members.count > 2 {
            let last = roster.members[roster.members.count - 1]
            roster.remove(last, as: last.id)
        }
        XCTAssertEqual([roster.nextToCheck().index, roster.nextToCheck().index, roster.nextToCheck().index], [0, 1, 0])
    }

    func testDroppedLayersAreReleasedInPortions() {
        func left(_ count: Int, all: Bool = false) -> Int {
            var dropped = GPUIDropped<Int>()
            for member in 0 ..< count { dropped.append(member) }
            dropped.release(all: all)
            XCTAssertEqual(dropped.members, Array(0 ..< dropped.members.count))
            return dropped.members.count
        }
        XCTAssertEqual([0, 24, 25, 384, 1600].map { left($0) }, [0, 0, 1, 360, 1500])
        XCTAssertEqual(left(1600, all: true), 0)
        var dropped = GPUIDropped<Int>()
        dropped.append(1)
        dropped.removeAll()
        XCTAssertTrue(dropped.members.isEmpty)
    }
}
#endif
