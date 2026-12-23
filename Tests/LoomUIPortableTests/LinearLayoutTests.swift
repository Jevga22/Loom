import Foundation
import LoomCore
@testable import LoomUI
import XCTest

final class LinearLayoutTests: XCTestCase {
    private let playing = LoomLinearOptions.Playback(duration: 10, begin: nil, offset: 0, speed: 1, seek: nil)

    private struct Bar {
        var state = LoomLinearLayout()
        var geometry = LoomLinearGeometry()
        var bounds = CGRect(x: 0, y: 0, width: 200, height: 20)
        var scale: CGFloat = 2

        mutating func step(_ value: CGFloat, scrubbing: Bool = false, animated: Bool = false) -> LoomLinearLayout.Step {
            state.step(to: value, geometry: geometry, bounds: bounds, scale: scale, scrubbing: scrubbing, animated: animated)
        }
    }

    func testAnUnchangedBarKeepsItsFrames() {
        var bar = Bar()
        XCTAssertEqual(bar.step(0), .place)
        XCTAssertEqual(bar.step(0), .keep)
        XCTAssertEqual(bar.step(0.5), .place)
        XCTAssertEqual(bar.step(0.5), .keep)
    }

    func testEveryMeasureOfTheBarPlacesItAgain() {
        var bar = Bar()
        XCTAssertEqual(bar.step(0.5), .place)
        let changes: [(inout Bar) -> Void] = [
            { $0.bounds.size.width = 300 }, { $0.scale = 1 }, { $0.geometry.height = 6 },
            { $0.geometry.insets = Insets(leading: 4) }, { $0.state.invalidate() }
        ]
        for change in changes {
            change(&bar)
            XCTAssertEqual(bar.step(0.5), .place)
            XCTAssertEqual(bar.step(0.5), .keep)
        }
    }

    func testAnAnimatedStepIsAlwaysPlaced() {
        var bar = Bar()
        XCTAssertEqual(bar.step(0.5, animated: true), .place)
        XCTAssertEqual(bar.step(0.5, animated: true), .place)
        XCTAssertEqual(bar.step(0.5), .keep)
    }

    func testPlaybackMovesWithoutPlacingTheBarAgain() {
        var bar = Bar()
        bar.state.play(playing)
        XCTAssertEqual(bar.step(0.1), .place)
        XCTAssertEqual(bar.step(0.2), .follow)
        XCTAssertEqual(bar.step(0.2), .keep)
        var sought = playing
        sought.offset = 5
        bar.state.play(sought)
        XCTAssertEqual(bar.state.playback, sought)
        XCTAssertEqual(bar.step(0.2), .follow)
        XCTAssertEqual(bar.step(0.2), .keep)
        bar.state.play(sought)
        XCTAssertEqual(bar.step(0.2), .keep)
    }

    func testStartingAndStoppingPlaybackPlacesTheBar() {
        var bar = Bar()
        XCTAssertEqual(bar.step(0.1), .place)
        bar.state.play(playing)
        XCTAssertEqual(bar.step(0.1), .place)
        bar.state.play(nil)
        XCTAssertEqual(bar.step(0.1), .place)
        XCTAssertEqual(bar.step(0.2), .place)
    }

    func testPlaybackPlacesTheBarWhenARangeOrThePreviewIsPassed() {
        var bar = Bar()
        bar.geometry.options = LoomLinearOptions(.record(["preview": 0.5, "ranges": .list([.list([0, 0.3])])]))
        bar.state.play(playing)
        XCTAssertEqual(bar.step(0.1), .place)
        XCTAssertEqual(bar.step(0.2), .follow)
        XCTAssertEqual(bar.step(0.4), .place)
        XCTAssertEqual(bar.step(0.45), .follow)
        XCTAssertEqual(bar.step(0.6), .place)
    }

    func testScrubbingDoesNotFollowPlayback() {
        var bar = Bar()
        bar.state.play(playing)
        XCTAssertEqual(bar.step(0.1), .place)
        XCTAssertEqual(bar.step(0.2, scrubbing: true), .place)
        XCTAssertEqual(bar.step(0.3, scrubbing: true), .place)
        XCTAssertEqual(bar.step(0.4), .place)
        XCTAssertEqual(bar.step(0.5), .follow)
    }
}
