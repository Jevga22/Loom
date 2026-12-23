import XCTest
@testable import LoomCore

final class SegmentSelectionTests: XCTestCase {
    private let values: [Double] = [-1, -0.5, 0, 1.9, 2, 3, 1e300, .infinity, -.infinity, .nan]

    private func update(_ selection: inout LoomSegmentSelection, to index: Int?, position: Double? = nil, shown: CGFloat? = nil,
                        overlapping: Bool = false, contentChanged: Bool = false) -> LoomSegmentSelection.Change {
        selection.update(to: index, position: position, shown: shown, count: 3, overlapping: overlapping, contentChanged: contentChanged)
    }

    func testExactIndexRejectsValuesOutsideTheTitles() {
        XCTAssertEqual(values.map { LoomSegmentSelection.exactIndex(of: $0, count: 3) }, [nil, 0, 0, 1, 2, nil, nil, nil, nil, nil])
        XCTAssertNil(LoomSegmentSelection.exactIndex(of: 0, count: 0))
    }

    func testNearestIndexClampsValuesToTheTitles() {
        XCTAssertEqual(values.map { LoomSegmentSelection.nearestIndex(of: $0, count: 3) }, [0, 0, 0, 1, 2, 2, 2, 2, 0, nil])
        XCTAssertNil(LoomSegmentSelection.nearestIndex(of: 0, count: 0))
    }

    func testOnlyALaterSelectionIsAnimated() {
        var selection = LoomSegmentSelection()
        XCTAssertEqual(update(&selection, to: 1), .move(to: 1, animated: false))
        XCTAssertEqual(update(&selection, to: 1, shown: 1), .keep)
        XCTAssertEqual(update(&selection, to: 2, shown: 1), .move(to: 2, animated: true))
        XCTAssertEqual(selection.index, 2)
    }

    func testAMissingSelectionClearsOnlyOverlappingSegments() {
        var selection = LoomSegmentSelection()
        selection.index = 1
        XCTAssertEqual(update(&selection, to: nil, shown: 1), .keep)
        XCTAssertEqual(selection.index, 1)
        XCTAssertEqual(update(&selection, to: nil, shown: 1, overlapping: true), .clear)
        XCTAssertNil(selection.index)
        XCTAssertEqual(update(&selection, to: nil, overlapping: true), .keep)
        XCTAssertEqual(update(&selection, to: nil, overlapping: true, contentChanged: true), .clear)
        XCTAssertEqual(update(&selection, to: 2, overlapping: true), .move(to: 2, animated: false))
    }

    func testNewContentPlacesOnlyAnOverlappingSelectionAgain() {
        var selection = LoomSegmentSelection()
        selection.index = 1
        XCTAssertEqual(update(&selection, to: 1, shown: 1, contentChanged: true), .keep)
        XCTAssertEqual(update(&selection, to: 1, shown: 1, overlapping: true, contentChanged: true), .move(to: 1, animated: true))
    }

    func testANewPositionMovesTheSelectionOnce() {
        var selection = LoomSegmentSelection()
        XCTAssertEqual(update(&selection, to: 0, position: 0), .move(to: 0, animated: false))
        XCTAssertEqual(update(&selection, to: 0, position: 0.4, shown: 0), .move(to: 0.4, animated: false))
        XCTAssertEqual(update(&selection, to: 0, position: 0.4, shown: 0), .keep)
        XCTAssertEqual(update(&selection, to: 0, position: 0, shown: 0.4), .move(to: 0, animated: true))
        XCTAssertEqual(update(&selection, to: 0, position: nil, shown: 0), .keep)
        XCTAssertEqual(selection.followedPosition, 0)
    }

    func testAPositionStaysInsideTheTitles() {
        var selection = LoomSegmentSelection()
        selection.index = 0
        XCTAssertEqual(update(&selection, to: 0, position: -3, shown: 0), .keep)
        XCTAssertEqual(selection.followedPosition, -3)
        XCTAssertEqual(update(&selection, to: 0, position: 9, shown: 0), .move(to: 2, animated: false))
        XCTAssertEqual(update(&selection, to: 1, position: -9, shown: 2), .move(to: 0, animated: false))
        XCTAssertEqual(selection.update(to: nil, position: 5, shown: 0, count: 0, overlapping: true, contentChanged: false), .clear)
        XCTAssertEqual(selection.followedPosition, 5)
    }

    func testAPositionGivenWithANewSelectionPlacesItThere() {
        var selection = LoomSegmentSelection()
        XCTAssertEqual(update(&selection, to: 0, position: 0), .move(to: 0, animated: false))
        XCTAssertEqual(update(&selection, to: 1, position: 0.6, shown: 0), .move(to: 0.6, animated: false))
        XCTAssertEqual(update(&selection, to: 2, position: 0.6, shown: 0.6), .move(to: 2, animated: true))
        XCTAssertEqual(update(&selection, to: 1, position: 1, shown: 2), .move(to: 1, animated: true))
    }

    func testARequestedSegmentReadsAsSelectedUntilTheSelectionChanges() {
        var selection = LoomSegmentSelection()
        selection.index = 0
        XCTAssertTrue(selection.isSelected(id: "a", at: 0))
        selection.requestedID = "b"
        XCTAssertFalse(selection.isSelected(id: "a", at: 0))
        XCTAssertTrue(selection.isSelected(id: "b", at: 1))
        XCTAssertEqual(update(&selection, to: 0, position: 0.5, shown: 0), .move(to: 0.5, animated: false))
        XCTAssertEqual(selection.requestedID, "b")
        XCTAssertEqual(update(&selection, to: 1, position: 0.5, shown: 0.5), .move(to: 1, animated: true))
        XCTAssertNil(selection.requestedID)
        XCTAssertFalse(selection.isSelected(id: "b", at: 0))
        XCTAssertTrue(selection.isSelected(id: "b", at: 1))
    }
}
