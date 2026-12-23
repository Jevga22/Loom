import Foundation
import LoomGeometry
import XCTest

final class MenuPanelLayoutTests: XCTestCase {
    private let bounds = CGRect(x: 0, y: 0, width: 200, height: 100)
    private let body = CGRect(x: 10, y: 5, width: 180, height: 90)
    private let collapsed = CGRect(x: 30, y: 20, width: 80, height: 40)

    func testPlainPanelFillsItsBounds() {
        let layout = LoomMenuPanelLayout(bounds: bounds, body: nil, backdrop: nil, clipsBackdrop: false, hostsContent: false)
        for rect in [layout.shape, layout.backdrop, layout.effect, layout.contentHost, layout.content] {
            XCTAssertEqual(rect, bounds)
        }
        XCTAssertEqual(layout.hairline, CGRect(x: -0.5, y: -0.5, width: 201, height: 101))
    }

    func testBodyMovesTheContentAndBackdropButKeepsTheOuterShape() {
        let layout = LoomMenuPanelLayout(bounds: bounds, body: body, backdrop: nil, clipsBackdrop: false, hostsContent: false)
        XCTAssertEqual(layout.shape, bounds)
        XCTAssertEqual(layout.backdrop, body)
        XCTAssertEqual(layout.effect, body)
        XCTAssertEqual(layout.content, body)
    }

    func testGlassPlacesTheEffectAtTheClipOriginAndOffsetsHostedContent() {
        let hosted = LoomMenuPanelLayout(bounds: bounds, body: body, backdrop: collapsed, clipsBackdrop: true, hostsContent: true)
        XCTAssertEqual(hosted.shape, collapsed)
        XCTAssertEqual(hosted.backdrop, collapsed)
        XCTAssertEqual(hosted.effect, CGRect(x: 0, y: 0, width: 80, height: 40))
        XCTAssertEqual(hosted.contentHost, hosted.effect)
        XCTAssertEqual(hosted.content, CGRect(x: -20, y: -15, width: 180, height: 90))
        let separate = LoomMenuPanelLayout(bounds: bounds, body: body, backdrop: collapsed, clipsBackdrop: true, hostsContent: false)
        XCTAssertEqual(separate.content, body)
    }

    func testCornerNeverExceedsHalfOfTheShorterSide() {
        XCTAssertEqual(LoomMenuPanelLayout.corner(12, in: bounds), 12)
        XCTAssertEqual(LoomMenuPanelLayout.corner(12, in: CGRect(x: 0, y: 0, width: 200, height: 10)), 5)
        XCTAssertEqual(LoomMenuPanelLayout.corner(12, in: CGRect(x: 0, y: 0, width: 0, height: 10)), 0)
    }

    func testCollapsedBackdropBlocksHitsOutsideItWithoutAskingForTheMask() {
        var asked = 0
        func hit(_ x: CGFloat, revealed: Bool, backdrop: CGRect?, glass: Bool = false) -> LoomMenuPanelLayout.Hit {
            LoomMenuPanelLayout.hit(at: CGPoint(x: x, y: 30), body: body, backdrop: backdrop, glass: glass, revealed: {
                asked += 1
                return revealed
            }())
        }
        XCTAssertEqual(hit(29, revealed: true, backdrop: collapsed), .panel)
        XCTAssertEqual(hit(110, revealed: true, backdrop: collapsed), .panel)
        XCTAssertEqual(asked, 0)
        XCTAssertEqual(hit(30, revealed: true, backdrop: collapsed), .content)
        XCTAssertEqual(hit(30, revealed: false, backdrop: collapsed), .panel)
        XCTAssertEqual(hit(29, revealed: false, backdrop: collapsed, glass: true), .siblings)
        XCTAssertEqual(hit(29, revealed: false, backdrop: body), .siblings)
        XCTAssertEqual(hit(29, revealed: true, backdrop: nil), .content)
        XCTAssertEqual(asked, 5)
    }

    func testSurfaceKeepsTheInsetAroundThePanelAndNeverGoesNegative() {
        XCTAssertEqual(LoomMenuPlacement.surfaceSize(content: CGSize(width: 120, height: 60)), CGSize(width: 160, height: 100))
        XCTAssertEqual(LoomMenuPlacement.panelFrame(in: CGSize(width: 160, height: 100)), CGRect(x: 20, y: 20, width: 120, height: 60))
        XCTAssertEqual(LoomMenuPlacement.panelFrame(in: CGSize(width: 30, height: 40)), CGRect(x: 20, y: 20, width: 0, height: 0))
    }

    func testTopPanelContentIsCenteredOnWholePointsAboveTheExtraSpace() {
        let frame = CGRect(x: 300, y: 400, width: 101, height: 110)
        XCTAssertEqual(LoomMenuPlacement.topPanelContentFrame(in: frame, content: CGSize(width: 60, height: 70), extra: 40),
                       CGRect(x: 20, y: 40, width: 60, height: 70))
        XCTAssertEqual(LoomMenuPlacement.topPanelContentFrame(in: frame, content: CGSize(width: 120, height: 70), extra: 0).minX, -10)
    }

    func testHostCoversEveryFrameWithRoomForTheShadowOnWholePoints() {
        XCTAssertNil(LoomMenuPlacement.hostFrame(containing: []))
        let menu = CGRect(x: 100.25, y: 200.5, width: 160, height: 100)
        XCTAssertEqual(LoomMenuPlacement.hostFrame(containing: [menu]), CGRect(x: 60, y: 160, width: 241, height: 181))
        let submenu = CGRect(x: 240, y: 150, width: 120, height: 80)
        XCTAssertEqual(LoomMenuPlacement.hostFrame(containing: [menu, submenu]), CGRect(x: 60, y: 110, width: 340, height: 231))
    }
}
