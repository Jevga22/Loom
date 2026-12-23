import XCTest
@testable import LoomUI

final class FrameDrivingPolicyTests: XCTestCase {
    func testDeferVisibilityAndSkippedFrameHelpers() {
        XCTAssertTrue(LoomFrameDrivingPolicy.canDeferToFrames(supportsOS: true, isVisible: true))
        XCTAssertFalse(LoomFrameDrivingPolicy.canDeferToFrames(supportsOS: false, isVisible: true))
        XCTAssertFalse(LoomFrameDrivingPolicy.canDeferToFrames(supportsOS: true, isVisible: false))

        XCTAssertEqual(LoomFrameDrivingPolicy.shouldNoteSkippedFrame(framePeriod: 1.0 / 60.0), 1.0 / 60.0)
        XCTAssertNil(LoomFrameDrivingPolicy.shouldNoteSkippedFrame(framePeriod: 0))
        XCTAssertNil(LoomFrameDrivingPolicy.shouldNoteSkippedFrame(framePeriod: nil))

        XCTAssertEqual(LoomFrameDrivingPolicy.resolvedDivisor(nil), 1)
        XCTAssertEqual(LoomFrameDrivingPolicy.resolvedDivisor(3), 3)
        XCTAssertEqual(LoomFrameDrivingPolicy.resolvedTransitions(nil), 0)
        XCTAssertEqual(LoomFrameDrivingPolicy.resolvedTransitions(5), 5)

        var fallbackCalls = 0
        func fallback(_ value: Bool) -> Bool {
            fallbackCalls += 1
            return value
        }
        XCTAssertFalse(LoomFrameDrivingPolicy.isVisible(playbackActive: false, clockVisible: true, ignoresOcclusionVisible: fallback(true)))
        XCTAssertEqual(fallbackCalls, 0)
        XCTAssertTrue(LoomFrameDrivingPolicy.isVisible(playbackActive: true, clockVisible: true, ignoresOcclusionVisible: fallback(false)))
        XCTAssertEqual(fallbackCalls, 0)
        XCTAssertFalse(LoomFrameDrivingPolicy.isVisible(playbackActive: true, clockVisible: false, ignoresOcclusionVisible: fallback(true)))
        XCTAssertEqual(fallbackCalls, 0)
        XCTAssertTrue(LoomFrameDrivingPolicy.isVisible(playbackActive: true, clockVisible: nil, ignoresOcclusionVisible: fallback(true)))
        XCTAssertEqual(fallbackCalls, 1)
    }
}
