import XCTest
import LoomCore
@testable import LoomUI

final class ChartPresentationStateTests: XCTestCase {
    private typealias Layout = ChartPresentationLayout

    func testHeaderClipAndErrorLabelUseLocalCoordinates() {
        let bounds = CGRect(x: 8, y: 4, width: 201, height: 101)
        XCTAssertTrue(Layout.canRender(bounds: bounds))
        XCTAssertFalse(Layout.canRender(bounds: CGRect(x: 0, y: 0, width: 1, height: 30)))
        XCTAssertEqual(Layout.headerFrame(bounds: bounds, headerHeight: ChartHeaderLayout.height), CGRect(x: 0, y: 0, width: 201, height: 40))
        let plot = ChartHoverState.plotRect(in: bounds, header: true)
        let clip = Layout.plotClip(plotRect: plot, sideInset: ChartHoverState.sideInset)
        XCTAssertEqual(clip.frame, CGRect(x: 0, y: 39, width: 201, height: 28))
        XCTAssertEqual(clip.boundsOrigin, CGPoint(x: -16, y: -1))
        XCTAssertEqual(Layout.errorLabelFrame(bounds: bounds, labelSize: CGSize(width: 300, height: 20)),
                       CGRect(x: 16, y: 40, width: 169, height: 20))
        XCTAssertTrue(Layout.needsAxisResync(axisScaleHeight: 25, plotHeight: plot.height))
        XCTAssertFalse(Layout.needsAxisResync(axisScaleHeight: 26, plotHeight: plot.height))
        XCTAssertFalse(Layout.shouldRenderChrome(isRenderingCurrentEpoch: true))
    }

    func testSkeletonKeepsAtLeastOneSeriesAndHonorsReducedMotion() {
        XCTAssertEqual(Layout.skeletonSeriesCount(0), 1)
        XCTAssertEqual(Layout.skeletonSeriesCount(4), 4)
        XCTAssertTrue(Layout.skeletonAnimated(optionsAnimated: true, reduceMotion: false))
        XCTAssertFalse(Layout.skeletonAnimated(optionsAnimated: true, reduceMotion: true))
        XCTAssertFalse(Layout.skeletonAnimated(optionsAnimated: false, reduceMotion: false))
        XCTAssertEqual(ChartSkeletonShimmerSpec.fromLocations, [-1, -0.5, 0])
        XCTAssertEqual(ChartSkeletonShimmerSpec.toLocations, [1, 1.5, 2])
        XCTAssertEqual(ChartSkeletonShimmerSpec.duration, 1.35)
    }
}
