#if LOOM_PORTABLE
import Foundation
import LoomCompiler
import LoomCore
@testable import LoomUI
import XCTest

final class PortableTableConfigurationTests: XCTestCase {

    func testArgumentsWinAndPaddingFollowsTheEffectiveMargin() throws {
        let view = try view("""
        meta table = ["margin": 0.125, "keep": 1, "padViewport": true]
        Rect()
        """)
        let document = view.runtime.document
        view.configureTable(from: document)
        XCTAssertEqual(view.lazyMargin, 0.125)
        XCTAssertEqual(view.lazyKeep, 1)
        XCTAssertEqual(view.lazyViewportPadding, 0.125)
        view.configureTable(from: document, margin: 0.2, keep: 6)
        XCTAssertEqual(view.lazyMargin, 0.2)
        XCTAssertEqual(view.lazyKeep, 6)
        XCTAssertEqual(view.lazyViewportPadding, 0.2)
    }

    func testPadViewportFalseClearsThePadding() throws {
        let view = try view("""
        meta table = ["margin": 0.125, "padViewport": false]
        Rect()
        """)
        view.configureTable(from: view.runtime.document)
        XCTAssertEqual(view.lazyMargin, 0.125)
        XCTAssertEqual(view.lazyViewportPadding, 0)
    }

    func testDocumentWithoutTableChangesNothing() throws {
        let view = try view("""
        meta structuralAnimation = 2
        meta background = "card"
        meta acceptsFocus = false
        meta lazyMargin = 0.4
        Rect()
        """)
        view.lazyKeep = 3
        view.lazyViewportPadding = 0.1
        view.suppressesRowMotion = true
        view.structuralAnimation = 0.7
        view.backgroundToken = "card"
        view.acceptsFocus = false
        view.configureTable(from: view.runtime.document, margin: 0.2, keep: 9)
        XCTAssertEqual(view.lazyMargin, 0.4)
        XCTAssertEqual(view.lazyKeep, 3)
        XCTAssertEqual(view.lazyViewportPadding, 0.1)
        XCTAssertTrue(view.suppressesRowMotion)
        XCTAssertEqual(view.structuralAnimation, 0.7)
        XCTAssertEqual(view.backgroundToken, "card")
        XCTAssertFalse(view.acceptsFocus)
    }

    func testTableOptionsChangeOnlyWhatPortableReads() throws {
        let view = try view("""
        meta table = ["margin": 0.125, "keep": 1, "padViewport": true, "suppressRowMotion": true,
            "followScroll": false, "aboveNatives": true, "updateOnScroll": false, "prewarmText": false, "liftContent": true]
        Rect()
        """)
        XCTAssertFalse(view.suppressesRowMotion)
        view.configureTable(from: view.runtime.document)
        XCTAssertEqual(view.lazyMargin, 0.125)
        XCTAssertEqual(view.lazyKeep, 1)
        XCTAssertEqual(view.lazyViewportPadding, 0.125)
        XCTAssertTrue(view.suppressesRowMotion)
        XCTAssertTrue(view.surface.session.hostRules.suppressesRowMotion)
        XCTAssertTrue(view.prewarmsListText)
        XCTAssertTrue(view.hostedViewsFollowScroll)
        XCTAssertFalse(view.aboveNativesInScrolls)
        XCTAssertFalse(view.liftsContentOverMedia)
    }
}
#endif
