import LoomCore
@testable import LoomUI
import XCTest

final class SplitDocumentStateTests: XCTestCase {
    private func state(slots: [String] = ["pane:1"], handle: CGRect? = nil, backdrop: CGRect? = nil, alpha: CGFloat = 0.5, trailing: Bool = false,
                       wallpaper: String? = nil, phase: Int = 0, inverted: Bool = false) -> LoomSplitDocumentState<String> {
        LoomSplitDocumentState(slots: slots, handle: handle, backdrop: backdrop, backdropAlpha: alpha, width: 500, trailing: trailing,
                               wallpaper: wallpaper, wallpaperPhase: phase, wallpaperInverted: inverted)
    }

    private func field(_ value: Value, _ name: String) -> Value? {
        guard case let .record(record) = value else { return nil }
        return record[name]
    }

    func testDocumentNamesThePanesFromFrontToBack() {
        let panes = [LoomSplitDocumentState<String>.pane("pane:1", at: 0), LoomSplitDocumentState<String>.pane("pane:3", at: 2)]
        XCTAssertEqual(state(trailing: true).value(panes: panes), .record([
            "panes": .list([.record(["slot": .string("pane:1"), "z": .int(0)]), .record(["slot": .string("pane:3"), "z": .int(-2)])]),
            "handle": .null, "backdrop": .null, "trailing": .bool(true),
        ]))
    }

    func testHandleNeedsAnArea() {
        let handle = CGRect(x: 296, y: 0, width: 8, height: 300)
        XCTAssertEqual(field(state(handle: handle).value(panes: []), "handle"), .list([.double(296), .double(0), .double(8), .double(300)]))
        XCTAssertNil(state(handle: CGRect(x: 296, y: 0, width: 0, height: 300)).handle)
        XCTAssertNil(state(handle: CGRect(x: 296, y: 0, width: 8, height: 0)).handle)
    }

    func testBackdropCoversFromItsPaneToTheFarEdge() {
        let trailing = state(backdrop: CGRect(x: 70, y: 0, width: 430, height: 300))
        XCTAssertEqual(trailing.backdropX, 70)
        XCTAssertEqual(field(trailing.value(panes: []), "backdrop"), .record(["x": .double(70), "cover": .double(100_000), "alpha": .double(0.5)]))
        XCTAssertEqual(state(backdrop: CGRect(x: 0, y: 0, width: 430, height: 300)).backdropX, 430 - 100_000)
        XCTAssertEqual(state(alpha: 0.7).backdropAlpha, 0)
        XCTAssertEqual(state(alpha: 0.7), state(alpha: 0.2), "a hidden backdrop has no opacity to compare")
    }

    func testWallpaperIsNamedOnlyWhenThereIsOne() {
        XCTAssertNil(field(state(phase: 3).value(panes: []), "wallpaper"))
        XCTAssertEqual(field(state(wallpaper: "blue", phase: 3, inverted: true).value(panes: []), "wallpaper"), .record(["phase": .int(3), "invert": .bool(true)]))
        XCTAssertNotEqual(state(wallpaper: "blue"), state(wallpaper: "green"), "another wallpaper renders again")
        XCTAssertNotEqual(state(slots: ["pane:1"]), state(slots: ["pane:1", "pane:2"]))
    }
}
