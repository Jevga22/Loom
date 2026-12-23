import XCTest
@testable import LoomUI

final class SearchStateTests: XCTestCase {
    func testSearchStateNormalizesNilRequestAndComparesByValue() {
        let empty = SearchState(state: .None, request: nil)
        XCTAssertEqual(empty.request, "")
        XCTAssertFalse(empty.responder)
        XCTAssertEqual(empty, SearchState(state: .None, request: ""))

        let focused = SearchState(state: .Focus, request: "loom", responder: true)
        XCTAssertEqual(focused.state, .Focus)
        XCTAssertEqual(focused.request, "loom")
        XCTAssertTrue(focused.responder)
        XCTAssertNotEqual(empty, focused)
    }

    func testSearchInteractionsForwardsCallbacks() {
        var stateCalls: [(SearchState, Bool)] = []
        var textCalls: [SearchState] = []
        var responderCalls: [SearchState] = []
        let interactions = SearchInteractions(
            { stateCalls.append(($0, $1)) },
            { textCalls.append($0) },
            responderModified: { responderCalls.append($0) }
        )
        let sample = SearchState(state: .Focus, request: "q", responder: true)
        interactions.stateModified(sample, true)
        interactions.textModified(sample)
        interactions.responderModified(sample)
        XCTAssertEqual(stateCalls.count, 1)
        XCTAssertTrue(stateCalls[0].1)
        XCTAssertEqual(textCalls, [sample])
        XCTAssertEqual(responderCalls, [sample])
    }
}
