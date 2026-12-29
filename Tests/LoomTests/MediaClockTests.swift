import LoomCore
import XCTest

final class MediaClockTests: XCTestCase {
    private let gif = LoomMediaTimeline(starts: [0, 0.1, 0.3, 0.6], duration: 1)

    private func source(_ flags: String) throws -> LoomMediaSource { try XCTUnwrap(LoomMediaSource("gif:wave" + flags)) }

    private func names(_ events: [Value]) -> [String] {
        events.map { event in
            guard case let .record(fields) = event else { return "" }
            return (fields["event"]?.text ?? "") + (fields["frame"] ?? fields["frames"] ?? .null).text
        }
    }

    private func play(_ steps: [(Double, String)]) throws -> [String] {
        var clock = LoomMediaClock()
        return try steps.map { time, flags in
            let shown = clock.show(try source(flags), gif, at: time)
            return "\(shown.frame)\(shown.moves ? ">" : "|")" + names(shown.events).joined(separator: ",")
        }
    }

    func testTriggersRunOncePerPassAlsoWhenFramesAreSkipped() throws {
        let at = ":loop:at=0,2"
        XCTAssertEqual(try play([(0, at), (0.05, at), (0.7, at), (1.02, at), (1.9, at)]), ["0>load4,frame0", "0>", "3>frame2", "0>loop3,frame0", "3>frame2"])
        XCTAssertEqual(try play([(0, ":once:at=3,8"), (4, ":once:at=3,8")]), ["0>load4", "3|frame3,end3"])
    }
}
