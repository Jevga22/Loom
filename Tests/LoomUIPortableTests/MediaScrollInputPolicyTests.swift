@testable import LoomUI
import XCTest

final class MediaScrollInputPolicyTests: XCTestCase {
    func testHitTargetRedirectRunsOnlyForAHitAndKeepsTheOriginalWhenDeclined() {
        XCTAssertNil(LoomMediaScrollInputPolicy.hitTarget(nil as Int?) { target in
            XCTFail("Redirect received a target without a hit")
            return target
        })
        XCTAssertEqual(LoomMediaScrollInputPolicy.hitTarget(1) { target in
            XCTAssertEqual(target, 1)
            return nil
        }, 1)
        XCTAssertEqual(LoomMediaScrollInputPolicy.hitTarget(1) { target in
            XCTAssertEqual(target, 1)
            return 2
        }, 2)
    }

    func testWheelWithoutAWindowBypassesBothInterceptors() {
        XCTAssertTrue(LoomMediaScrollInputPolicy.forwardsWheel(
            in: nil as Int?,
            applyExternalScroll: {
                XCTFail("External scroll ran without a window")
                return true
            },
            isLiveSwiping: { _ in
                XCTFail("Swipe check ran without a window")
                return true
            }
        ))
    }

    func testExternalWheelHandlerTakesPriorityOverLiveSwipe() {
        var calls = 0
        XCTAssertFalse(LoomMediaScrollInputPolicy.forwardsWheel(
            in: 1,
            applyExternalScroll: {
                calls += 1
                return true
            },
            isLiveSwiping: { _ in
                XCTFail("Swipe check ran after external scroll consumed the event")
                return false
            }
        ))
        XCTAssertEqual(calls, 1)
    }

    func testWheelFallsThroughOnlyWhenNeitherInterceptorConsumesIt() {
        for live in [false, true] {
            var appliedExternalScroll = false
            let forwardsWheel = LoomMediaScrollInputPolicy.forwardsWheel(
                in: 1,
                applyExternalScroll: {
                    appliedExternalScroll = true
                    return false
                },
                isLiveSwiping: { window in
                    XCTAssertTrue(appliedExternalScroll)
                    XCTAssertEqual(window, 1)
                    return live
                }
            )
            XCTAssertEqual(forwardsWheel, !live)
        }
    }
}
