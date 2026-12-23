import XCTest
import LoomCore
@testable import LoomUI

final class DocumentModalActionPolicyTests: XCTestCase {
    func testBindingConfigCoversFlagsUnknownKeysAndFallbacks() {
        let config = LoomDocumentModalBindingConfig(LoomRecord(["any": .bool(true), "escape": .bool(true), "enter": .bool(true), "pointer": .bool(true), "responder": .bool(true)]))
        XCTAssertTrue(config.enabled("any"))
        XCTAssertTrue(config.enabled("escape"))
        XCTAssertTrue(config.enabled("enter"))
        XCTAssertTrue(config.enabled("pointer"))
        XCTAssertTrue(config.enabled("responder"))
        XCTAssertFalse(config.enabled("unknown"))
        XCTAssertEqual(config.fallback(for: "any"), .rejected)
        XCTAssertEqual(config.fallback(for: "pointer"), .rejected)
        XCTAssertEqual(config.fallback(for: "escape"), .invokeNext)
        XCTAssertEqual(config.fallback(for: "enter"), .invokeNext)
        XCTAssertEqual(config.fallback(for: "unknown"), .invokeNext)
    }

    func testSizeModesClassifyKnownAndUnknownNames() {
        XCTAssertEqual(LoomDocumentModalSizeMode("measure"), .measure)
        XCTAssertEqual(LoomDocumentModalSizeMode("window"), .window)
        XCTAssertEqual(LoomDocumentModalSizeMode("clip"), .clip)
        XCTAssertEqual(LoomDocumentModalSizeMode("unknown"), .none)
        XCTAssertEqual(LoomDocumentModalSizeMode(nil), .none)
    }

    func testDismissActionCoversAllKindsAndLandingCancellation() {
        let cases: [(LoomDocumentModalDismissKind, LoomDocumentModalDismissAction)] = [
            (.common, .animate(.common(nil), .none)),
            (.noMorph, .animate(.common(nil), .none)),
            (.noneDelayed(0.2), .animate(.delayed(0.2), .none)),
            (.animateBackground, .animate(.common(nil), .none)),
            (.scaleToRect, .animate(.common(nil), .scaleView)),
            (.scaleLayerToRect, .animate(.common(nil), .scaleLayer))
        ]
        for (kind, expected) in cases {
            XCTAssertEqual(LoomDocumentModalDismissAction.decide(isLiveLandingSource: false, heldRegionLands: false, dismissal: kind, layerMotion: nil), expected)
            let flight: LoomDocumentModalDismissAction.Flight
            switch expected {
            case let .animate(_, selectedFlight): flight = selectedFlight
            case let .cancelLiveMorph(_, selectedFlight): flight = selectedFlight
            }
            let background: LoomDocumentModalDismissAction.Background
            if case let .noneDelayed(duration) = kind { background = .delayed(duration) } else { background = .common(0.3) }
            XCTAssertEqual(LoomDocumentModalDismissAction.decide(isLiveLandingSource: false, heldRegionLands: false, dismissal: kind, layerMotion: 0.3), .animate(background, flight))
        }
        XCTAssertEqual(LoomDocumentModalDismissAction.decide(isLiveLandingSource: true, heldRegionLands: false, dismissal: .common, layerMotion: 0.2), .cancelLiveMorph(.common(0.2), .none))
        XCTAssertEqual(LoomDocumentModalDismissAction.decide(isLiveLandingSource: false, heldRegionLands: true, dismissal: .common, layerMotion: nil), .cancelLiveMorph(.common(nil), .none))
    }

    func testLayerFlightChecksRectAndHoldVisibilityRestoresState() {
        XCTAssertFalse(LoomDocumentModalDismissAction.shouldFlyLayer(oldRect: .zero))
        XCTAssertTrue(LoomDocumentModalDismissAction.shouldFlyLayer(oldRect: CGRect(x: 1, y: 2, width: 3, height: 4)))
        XCTAssertEqual(LoomDocumentModalHoldVisibility.decide(hostsVisualEffect: true, hidden: false, opacity: nil), .hideView(restoreHidden: false))
        XCTAssertEqual(LoomDocumentModalHoldVisibility.decide(hostsVisualEffect: true, hidden: true, opacity: 0.5), .hideView(restoreHidden: true))
        XCTAssertEqual(LoomDocumentModalHoldVisibility.decide(hostsVisualEffect: false, hidden: false, opacity: nil), .zeroOpacity(restoreOpacity: nil))
        XCTAssertEqual(LoomDocumentModalHoldVisibility.decide(hostsVisualEffect: false, hidden: true, opacity: 0.5), .zeroOpacity(restoreOpacity: 0.5))
    }
}
