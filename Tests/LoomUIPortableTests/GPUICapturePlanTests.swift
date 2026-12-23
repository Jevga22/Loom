import Foundation
@testable import LoomUI
import XCTest

final class GPUICapturePlanTests: XCTestCase {
    func testPixelSizeAndCompositionFrame() {
        XCTAssertEqual(GPUICapturePlan.pixelSize(for: CGSize(width: 100.4, height: 50.6), scale: 2), .init(width: 201, height: 101))
        XCTAssertEqual(GPUICapturePlan.compositionFrame(windowSize: CGSize(width: 800, height: 500), boundsSize: CGSize(width: 800, height: 620)), CGRect(x: 0, y: 0, width: 800, height: 620))
        XCTAssertEqual(GPUICapturePlan.compositionFrame(windowSize: CGSize(width: 800, height: 700), boundsSize: CGSize(width: 800, height: 620)), CGRect(x: 0, y: 0, width: 800, height: 700))
    }

    func testMirrorPayloadValidationGuardsZeroMismatchAndOverflow() {
        XCTAssertTrue(GPUICapturePlan.isValidMirrorPayload(byteCount: 1600, width: 20, height: 20))
        XCTAssertFalse(GPUICapturePlan.isValidMirrorPayload(byteCount: 1599, width: 20, height: 20))
        XCTAssertFalse(GPUICapturePlan.isValidMirrorPayload(byteCount: 0, width: 0, height: 20))
        XCTAssertFalse(GPUICapturePlan.isValidMirrorPayload(byteCount: 0, width: 20, height: -1))
        XCTAssertFalse(GPUICapturePlan.isValidMirrorPayload(byteCount: 4, width: Int.max, height: 2))
    }

    func testShouldDescribeChecksVisibilityOpacityAndDepth() {
        XCTAssertTrue(GPUICapturePlan.shouldDescribe(isHidden: false, opacity: 0.5, depth: 0))
        XCTAssertFalse(GPUICapturePlan.shouldDescribe(isHidden: true, opacity: 1, depth: 0))
        XCTAssertFalse(GPUICapturePlan.shouldDescribe(isHidden: false, opacity: 0.001, depth: 0))
        XCTAssertFalse(GPUICapturePlan.shouldDescribe(isHidden: false, opacity: 1, depth: 60))
    }

    func testFormatDescriptionLineMatchesExpectedFormat() {
        let line = GPUICapturePlan.formatDescriptionLine(.init(
            depth: 2,
            typeName: "CALayer",
            ownerName: "Owner",
            frame: CGRect(x: 1, y: 2, width: 30, height: 40),
            kind: "rect",
            backgroundHex: 0xff00aa,
            contentsDescription: "CGImage",
            clips: true,
            maskTypeName: "CAShapeLayer",
            flipped: true,
            filtersText: "[blur]",
            blendText: "multiply",
            cornerRadius: 8,
            opacity: 0.5,
            zPosition: 3,
            animationKeys: ["pos", "alpha"]
        ))
        XCTAssertEqual(line, "  CALayer @Owner [1.0,2.0 30.0x40.0] rect bg=ff00aa contents=CGImage clips mask=CAShapeLayer flipped filters=[blur] blend=multiply r=8.0 a=0.5 z=3.0 anim=pos,alpha")

        let plain = GPUICapturePlan.formatDescriptionLine(.init(
            depth: 0,
            typeName: "CALayer",
            ownerName: nil,
            frame: CGRect(x: 0, y: 0, width: 10, height: 10),
            kind: "plain",
            backgroundHex: nil,
            contentsDescription: nil,
            clips: false,
            maskTypeName: nil,
            flipped: false,
            filtersText: nil,
            blendText: nil,
            cornerRadius: 0,
            opacity: 1,
            zPosition: 0,
            animationKeys: nil
        ))
        XCTAssertEqual(plain, "CALayer [0.0,0.0 10.0x10.0] plain")
    }
}
