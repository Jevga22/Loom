import Foundation
@testable import LoomUI
import XCTest

final class TextDropTests: XCTestCase {
    private let word = NSRange(location: 4, length: 3)

    func testOnlyAPlaceWithinTheDraggedTextIsInside() {
        XCTAssertEqual((3...8).filter { LoomTextDrop.isInside($0, dragged: word) }, [5, 6])
        XCTAssertFalse(LoomTextDrop.isInside(5, dragged: nil))
    }

    func testTextMovesWithinItsEditorAndIsCopiedFromElsewhere() {
        let both = LoomTextDropOffer(copy: true, move: true)
        XCTAssertEqual(LoomTextDrop.action(offer: both, fromSelf: true), .move)
        XCTAssertEqual(LoomTextDrop.action(offer: both, fromSelf: false), .copy)
        XCTAssertEqual(LoomTextDrop.action(offer: LoomTextDropOffer(copy: true), fromSelf: true), .copy)
        XCTAssertEqual(LoomTextDrop.action(offer: LoomTextDropOffer(generic: true), fromSelf: false), .generic)
        XCTAssertEqual(LoomTextDrop.action(offer: LoomTextDropOffer(move: true), fromSelf: false), .none)
    }

    func testTextMovesOnlyWhileItsRangeExists() {
        XCTAssertEqual(LoomTextDrop.movable(word, action: .move, length: 7), word)
        XCTAssertNil(LoomTextDrop.movable(word, action: .move, length: 6))
        XCTAssertNil(LoomTextDrop.movable(word, action: .copy, length: 7))
        XCTAssertNil(LoomTextDrop.movable(nil, action: .move, length: 7))
    }

    func testThePlaceShiftsOnlyBehindTheRemovedText() {
        XCTAssertEqual([0, 4, 7, 10].map { LoomTextDrop.index($0, afterRemoving: word) }, [0, 4, 4, 7])
    }

    func testTheDraggedTextGoesAwayOnlyWhenItWasMoved() {
        XCTAssertEqual(LoomTextDrop.removedAtTheEnd(word, movedAway: true, length: 7), word)
        XCTAssertNil(LoomTextDrop.removedAtTheEnd(word, movedAway: false, length: 7))
        XCTAssertNil(LoomTextDrop.removedAtTheEnd(word, movedAway: true, length: 6))
    }
}
