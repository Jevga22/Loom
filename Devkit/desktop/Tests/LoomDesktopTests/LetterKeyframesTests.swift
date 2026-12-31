@testable import LoomRenderer
import LoomCore
import XCTest

final class LetterKeyframesTests: XCTestCase {
    private let size = CGSize(width: 120, height: 60)

    private func stage(_ content: String, state: String = "") throws -> PaintStage {
        try PaintStage("\(state)\nZStack(alignment: .topLeading) { \(content) }.fillWidth().fillHeight()", size)
    }

    private func line(_ keys: [Double], _ values: [Double], _ at: Double) -> Double {
        guard let next = keys.firstIndex(where: { $0 > at }), next > 0 else { return at < keys[0] ? values[0] : values[values.count - 1] }
        return values[next - 1] + (values[next] - values[next - 1]) * (at - keys[next - 1]) / (keys[next] - keys[next - 1])
    }

    private func list(_ values: [Double]) -> String { "[" + values.map { String($0) }.joined(separator: ", ") + "]" }

    func testCopiesDrawWhatSeparateTextsDraw() throws {
        let keys = [0, 0.2, 0.5, 0.8, 1.0], y = [10.0, 4, 6, 9, 10], spacing = [0.0, 6, 4, 2, 0], counts = [0.0, 4, 3, 2, 0], alpha = [0.0, 1, 0.8, 0.5, 0]
        let weights: [[Double]] = [[0.8], [0.8], [0.8, 0], [0.8, 0.9, 0], [0.8, 1.1, 0.3, 0]], strings = ["", "A", "B", "C", ""]
        let copies = "copies: [\"count\": 3, \"spacing\": \(list(spacing)), \"counts\": \(list(counts)), \"alpha\": \(list(alpha)), \"weights\": [\(weights.map(list).joined(separator: ", "))], \"color\": \"secondary\"]"
        func text(_ string: String, _ style: String) -> String { "Text(\"\(string)\").font(size: 20).frame(width: 40, height: 30)\(style)" }
        let track = "text: [\(strings.map { "\"\($0)\"" }.joined(separator: ", "))], y: \(list(y)), opacity: \(list(alpha.map { $0 * 0.8 })), times: \(list(keys)), duration: 1, curve: \"linear\", since: 1"
        let smear = text("", ".offset(y: 10).opacity(0).keyframes(\(track), sampled: true, \(copies)).id(\"t\")")
        let opacity = alpha.map { $0 * 0.8 }
        for at in [0.1, 0.25, 0.4, 0.65, 0.9] {
            let string = strings[keys.lastIndex { $0 <= at }!]
            var parts = [(0.0, line(keys, opacity, at), "")]
            for index in 0..<2 {
                let offsets = keys.indices.map { counts[$0] > 1 ? -spacing[$0] * min(1, Double(index + 1) / (counts[$0] - 1)) : 0 }
                let fades = keys.indices.map { Int(counts[$0]) > index + 1 ? alpha[$0] * weights[Int(counts[$0])][index + 1] : 0 }
                parts.append((line(keys, offsets, at), min(1, line(keys, fades, at)), ".color(.secondary)"))
            }
            let apart = parts.map { text(string, "\($0.2).offset(y: \(line(keys, y, at) + $0.0)).opacity(\($0.1))") }.joined(separator: "\n")
            XCTAssertEqual(try stage(smear).shot(1 + at), try stage(apart).shot(), "\(at)")
        }
    }

    func testAFallDrawsItsLettersAndLeavesNothing() throws {
        let fall = "[\"spans\": [[0.1, 0.5]], \"step\": 0.015, \"start\": 0.1, \"duration\": 0.5, \"travel\": 30, \"limit\": 13.8, \"line\": 15, \"scale\": 0.04, \"enter\": 0.4, \"head\": 0.8, \"path\": [1.9, 0.9], \"speed\": [5.7, 1.8], \"above\": 1, \"first\": 2, \"per\": 1.2, \"most\": 14, \"tick\": 0.045, \"firstTick\": 2, \"glyphs\": [\"A\", \"B\", \"C\", \"D\", \"E\", \"F\", \"G\", \"H\", \"I\", \"J\"], \"length\": 1, \"base\": 12]"
        let source = "Text(\"\").font(size: 20).frame(width: 40, height: 30).offset(y: 12).opacity(0).keyframes(fall: \(fall), duration: 1, curve: \"linear\", since: 1, sampled: true, copies: [\"weights\": [[0.8], [0.8], [0.8, 0.4], [0.8, 0.6, 0.3]], \"color\": \"secondary\"]).id(\"t\")"
        let empty = try stage("").shot()
        XCTAssertNotEqual(try stage(source).shot(1.4), empty)
        XCTAssertEqual(try stage(source).shot(1.7), empty)
        XCTAssertEqual(try stage(source).shot(1.4, 2.5), empty)
    }
}
