import Foundation
import LoomCore
import XCTest
@testable import LoomRenderer

final class ParagraphCacheTests: XCTestCase {
    func testSplitLinesKeepTheOriginalUTF16OffsetsAndCRLFPairs() {
        prepareDesktopText()
        let shaper = HostTextShaper()
        let style = shaper.style(Face(family: Palette.system, size: 14, weight: 400))
        let space = shaper.clusters(of: " ", style: style).first?.advance ?? 0
        for text in ["", "\n", "\n\n", "a\n", "\nb", "a\r\nb", "א\r\n\n🙂\n", "e\u{301}\n👩🏽‍💻\n\n漢字", "\r\n\r\n"] {
            var expected: [LoomGlyphCluster] = []
            var offset = 0
            for (index, line) in text.split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
                if index > 0 {
                    expected.append(LoomGlyphCluster(range: NSRange(location: offset, length: 1), advance: space))
                    offset += 1
                }
                for cluster in shaper.clusters(of: String(line), style: style) {
                    expected.append(LoomGlyphCluster(range: NSRange(location: offset + cluster.range.location, length: cluster.range.length),
                                                     advance: cluster.advance, hasColor: cluster.hasColor))
                }
                offset += line.utf16.count
            }
            XCTAssertEqual(shaper.clusters(of: text, style: style), expected, text.debugDescription)
            XCTAssertEqual(shaper.withoutRemembering { shaper.clusters(of: text, style: style) }, expected, text.debugDescription)
        }
    }

    func testRepeatedHitsReturnTheRightClustersAfterAPrivateLine() {
        prepareDesktopText()
        let shaper = HostTextShaper()
        let style = shaper.style(Face(family: Palette.system, size: 14, weight: 400))
        let text = "a\u{301} 中文 🙂"
        let first = shaper.clusters(of: text, style: style)
        XCTAssertFalse(first.isEmpty)
        XCTAssertEqual(shaper.clusters(of: text, style: style), first)
        let other = shaper.withoutRemembering { shaper.clusters(of: "private", style: style) }
        XCTAssertFalse(other.isEmpty)
        XCTAssertNotEqual(first, other)
        XCTAssertEqual(shaper.clusters(of: text, style: style), first)
        XCTAssertEqual(shaper.clusters(of: text, style: style), first)
    }

    func testPrivateLinesShapeLikePublicText() {
        prepareDesktopText()
        let shaper = HostTextShaper()
        let style = shaper.style(Face(family: Palette.system, size: 14, weight: 400))
        let lines = ["e\u{301}", "سري", "🙂", "你好"]
        let text = lines.joined(separator: "\n")
        let privateClusters = shaper.withoutRemembering { shaper.clusters(of: text, style: style) }
        XCTAssertFalse(privateClusters.isEmpty)
        XCTAssertEqual(shaper.clusters(of: text, style: style), privateClusters)
    }
}
