import XCTest
import LoomCoreAnimation
@testable import LoomNavigation

final class NavigationLayoutTests: XCTestCase {
    func testLayoutTokensDriveBothSwipeAndTransitionAndRestoreDefaults() {
        defer { LoomNavigationStage.installLayoutTokens([:]) }
        LoomNavigationStage.installLayoutTokens(["navigationDepth": 4, "modalShadowRadius": 8])
        XCTAssertEqual(LoomNavigationStage.retreat(width: 600, fullSlide: false), -150)
        XCTAssertEqual(LoomNavigationStage.swipePosition(delta: 200, width: 600, activeX: 0, previousX: -150, fullSlide: false).previous, -100)
        XCTAssertEqual(LoomModalTransition.shadowRadius, 8)
        LoomNavigationStage.installLayoutTokens([:])
        XCTAssertEqual(LoomNavigationStage.retreat(width: 600, fullSlide: false), -200)
        XCTAssertEqual(LoomModalTransition.shadowRadius, 20)
    }

    func testMorphSamplesCoverBothEndsAndRetainLiveControlExposure() throws {
        let control = CGRect(x: 0, y: 0, width: 40, height: 40)
        let modal = CGRect(x: 0, y: 0, width: 300, height: 400)
        let motion = ModalMotion(control: control, modal: modal, opening: true, springs: ModalMotion.springs(opening: true))
        let style = ModalMorphStyle(cornerRadius: 20, controlCornerRadius: 12, controlCorners: LoomModalTransition.allCorners.rawValue, borderWidth: 1, backgroundAlpha: 1, hasControl: true)
        let anchor = CGPoint(x: 0.5, y: 0.5)
        let frames = motion.morph(from: control, count: 3, style: style, contentSize: modal.size, contentAnchor: anchor)
        XCTAssertEqual(frames.count, 3)
        let first = try XCTUnwrap(frames.first)
        let landing = ModalMorphLanding(frame: control, viewport: modal)
        let live = motion.morph(from: control, count: 2, style: style, contentSize: modal.size, contentAnchor: anchor, landing: landing) {
            CGPoint(x: $0.x < 30 ? $0.x + 400 : 20, y: 20)
        }
        let last = try XCTUnwrap(live.last)
        XCTAssertEqual(first.radius, 12)
        XCTAssertEqual(first.backgroundOpacity, 0)
        XCTAssertEqual(live.first?.backgroundOpacity, 1)
        XCTAssertEqual(last.controlOpacity, 0)
        XCTAssertEqual(last.contentOpacity, 1)
        XCTAssertEqual(last.contentScale, 1)
        XCTAssertEqual(last.shadowOpacity, 0.26, accuracy: 0.00001)
        XCTAssertEqual(last.contentPosition.y, 200)
    }
}
