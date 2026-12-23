@testable import LoomUI
import XCTest

final class MetalGlassGroupDrawStateTests: XCTestCase {
    func testReuseRequiresMatchingCleanAndInactiveOutput() {
        var state = MetalGlassGroupDrawState()
        XCTAssertEqual(state.step(signature: 7, still: false, active: false, hasOutput: true, outputIsSurface: false), .draw)
        state.begin(signature: 7)
        XCTAssertEqual(state.step(signature: 7, still: false, active: false, hasOutput: true, outputIsSurface: true), .reuse)
        XCTAssertEqual(state.step(signature: 7, still: false, active: true, hasOutput: true, outputIsSurface: true), .draw)
        XCTAssertTrue(state.lastActive)
        XCTAssertEqual(state.step(signature: 7, still: false, active: false, hasOutput: false, outputIsSurface: false), .draw)
        XCTAssertFalse(state.lastActive)
        XCTAssertEqual(state.step(signature: 8, still: false, active: false, hasOutput: true, outputIsSurface: true), .draw)
    }

    func testStillFrameReusesAnImageAndBypassesTheSubmissionLimit() {
        var state = MetalGlassGroupDrawState()
        state.begin(signature: 7)
        state.submit()
        state.submit()
        XCTAssertEqual(state.step(signature: 7, still: true, active: false, hasOutput: true, outputIsSurface: false), .reuse)
        XCTAssertEqual(state.step(signature: 7, still: true, active: false, hasOutput: true, outputIsSurface: true), .draw)
        XCTAssertFalse(state.dirty)
        XCTAssertTrue(state.lastActive)
    }

    func testWaitingMarksLiveFrameDirtyUntilItCanBeDrawn() {
        var state = MetalGlassGroupDrawState()
        state.begin(signature: 7)
        state.submit()
        state.submit()
        XCTAssertEqual(state.step(signature: 7, still: false, active: false, hasOutput: true, outputIsSurface: true), .reuse)
        XCTAssertEqual(state.step(signature: 8, still: false, active: false, hasOutput: true, outputIsSurface: true), .wait)
        XCTAssertTrue(state.dirty)
        state.complete()
        XCTAssertEqual(state.step(signature: 7, still: false, active: false, hasOutput: true, outputIsSurface: true), .draw)
        XCTAssertTrue(state.lastActive)
        state.complete()
        XCTAssertEqual(state.step(signature: 7, still: false, active: false, hasOutput: true, outputIsSurface: true), .draw)
        XCTAssertFalse(state.lastActive)
    }

    func testRejectionAndInvalidationKeepEarlierSubmissionsAccountedFor() {
        var state = MetalGlassGroupDrawState()
        state.begin(signature: 7)
        state.submit()
        state.finish()
        state.begin(signature: 8)
        state.submit()
        state.rejectSubmission()
        XCTAssertEqual(state.inFlight, 1)
        XCTAssertEqual(state.draws, 1)
        XCTAssertTrue(state.dirty)
        state.dirty = false
        XCTAssertEqual(state.step(signature: 8, still: false, active: false, hasOutput: true, outputIsSurface: true), .draw)

        state.begin(signature: 9)
        state.invalidate()
        XCTAssertEqual(state.inFlight, 1)
        XCTAssertTrue(state.dirty)
        state.dirty = false
        XCTAssertEqual(state.step(signature: 9, still: false, active: false, hasOutput: true, outputIsSurface: true), .draw)
        state.complete()
        XCTAssertEqual(state.inFlight, 0)
        XCTAssertEqual(state.draws, 1)
    }
}
