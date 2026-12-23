import XCTest
import LoomCore
@testable import LoomUI

final class MetalSegmentedPolicyTests: XCTestCase {
    func testFrameExposesProgramOffsets() {
        let layout = MetalGlassSegmentedLayout(labels: ["Day"], advances: [23.5], size: .large)
        let state = MetalGlassSegmentedLens.State(rect: layout.pillFrames[0], p: 0.5, lifted: true, selected: 0,
                                                  platter: MetalGlassPress.State(scale: 1.04, glowCenter: .zero, glowSize: 96,
                                                                                glowOpacity: 0.4, bigGlowOpacity: 0.3, active: true),
                                                  animating: false)
        let frame = LoomGlassSegmentedFrame(layout: layout, state: state, dark: false, key: true, origin: .zero)
        XCTAssertEqual(frame.core.layout, layout)
        XCTAssertEqual(frame.pillOffset, -0.08)
        XCTAssertEqual(frame.labelOffset, -1)
    }

    func testScenesUseSharedControlSceneCache() throws {
        let first = try XCTUnwrap(LoomGlassSegmentedScenes.platter(.large, dark: true, key: false))
        let second = try XCTUnwrap(LoomGlassSegmentedScenes.platter(.large, dark: true, key: false))
        XCTAssertEqual(first, second)
        XCTAssertNotNil(LoomGlassSegmentedScenes.lens(frame: .zero, canvas: [100, 40], scale: 2))
    }
}
